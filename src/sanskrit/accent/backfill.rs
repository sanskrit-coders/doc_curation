//! Port of `doc_curation.sanskrit.accent.backfill` core helpers.
//! Batch directory traversal/CLI orchestration remains Python glue (printing, md_curation prefill).

use regex::Regex;

use super::provenance::{
    backfill_corpora_in_padapatha_markdown, VedicCorpusCounter, CORPUS_TAGS,
};

#[derive(Clone, Debug, Default)]
pub struct BackfillStats {
    pub scanned: i64,
    pub modified: i64,
    pub lines_changed: i64,
    pub self_cite_hits: i64,
    pub bad_tag_hits: i64,
    pub unbalanced_hits: i64,
    pub provenance_error_hits: i64,
    pub modified_files: Vec<String>,
    pub refreshed_containers: Vec<String>,
    pub warnings: Vec<String>,
}

pub fn is_balanced_details(text: &str) -> bool {
    let open = Regex::new(r"<details\b").unwrap().find_iter(text).count() as i64;
    let close = Regex::new(r"</details>").unwrap().find_iter(text).count() as i64;
    open == close
}

pub fn count_details_tags(text: &str) -> (i64, i64) {
    let open = Regex::new(r"<details\b").unwrap().find_iter(text).count() as i64;
    let close = Regex::new(r"</details>").unwrap().find_iter(text).count() as i64;
    (open, close)
}

pub fn backfill_markdown(text: &str, counter: &VedicCorpusCounter, corpora: &Vec<String>, skip_js_includes: bool, populate_bare_padas: bool) -> String {
    backfill_corpora_in_padapatha_markdown(text, counter, corpora, skip_js_includes, populate_bare_padas)
}

pub fn known_corpus_tag(tag: &str) -> bool {
    CORPUS_TAGS.iter().any(|t| *t == tag)
}
