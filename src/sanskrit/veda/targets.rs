//! Typed registry of Vedic śākhā corpora loaded from `cross_veda_targets.toml`
//! ported from `doc_curation_projects/veda/dedup/targets.py`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

pub const DEFAULT_TARGETS_TOML: &str = include_str!("../../../data/cross_veda_targets.toml");

#[derive(Debug, Clone, Deserialize)]
pub struct VedaCorpusSpec {
    pub name: String,
    #[serde(rename = "shAkha_label")]
    pub shakha_label: String,
    pub pada_label: String,
    pub sayana_variant_label: String,
    #[serde(default)]
    pub bb_variant_label: String,
    #[serde(default)]
    pub keith_variant_label: String,
    #[serde(default)]
    pub dayananda_qual: String,
    #[serde(default)]
    pub has_two_part_rk: bool,
    #[serde(default)]
    pub content_dir: Option<PathBuf>,
    #[serde(default)]
    pub vp_dir: Option<PathBuf>,
    #[serde(default)]
    pub sarva_dir: Option<PathBuf>,
    #[serde(default)]
    pub vp_url_prefix: String,
    #[serde(default)]
    pub sarva_url_prefix: String,
    #[serde(default)]
    pub yajuh_vp_dir: Option<PathBuf>,
    #[serde(default)]
    pub yajuh_vp_url: String,
    #[serde(default)]
    pub yajuh_sarva_dir: Option<PathBuf>,
    #[serde(default)]
    pub yajuh_sarva_url: String,
    #[serde(default)]
    pub yajuh_sarva_prastuti_dir: Option<PathBuf>,
    #[serde(default)]
    pub yajuh_sarva_prastuti_url: String,
    #[serde(default)]
    pub brahmana_vp_dir: Option<PathBuf>,
    #[serde(default)]
    pub brahmana_vp_url: String,
    #[serde(default)]
    pub brahmana_sarva_dir: Option<PathBuf>,
    #[serde(default)]
    pub brahmana_sarva_url: String,
    #[serde(default)]
    pub brahmana_sarva_prastuti_dir: Option<PathBuf>,
    #[serde(default)]
    pub brahmana_sarva_prastuti_url: String,
    #[serde(default)]
    pub heading_level: usize,
}

#[derive(Debug, Deserialize)]
struct TargetsToml {
    corpora: BTreeMap<String, VedaCorpusSpec>,
}

pub fn load_corpus_specs(config_path: Option<&Path>) -> Result<BTreeMap<String, VedaCorpusSpec>, String> {
    let raw = match config_path {
        Some(p) => fs::read_to_string(p).map_err(|e| e.to_string())?,
        None => DEFAULT_TARGETS_TOML.to_string(),
    };
    let parsed: TargetsToml = toml::from_str(&raw).map_err(|e| e.to_string())?;
    Ok(parsed.corpora)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_embedded_cross_veda_targets() {
        let specs = load_corpus_specs(None).unwrap();
        assert!(specs.contains_key("RV"));
        assert!(specs.contains_key("TS"));
        assert!(specs.contains_key("AV-P"));
        assert!(specs["RV"].has_two_part_rk);
    }
}
