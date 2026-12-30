//! Mahābhārata Pālimāru extra-block PM token hyphenation helpers
//! ported from `doc_curation_projects/puraaNa/mahaabhaarata/daxinatya_merger.py`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::OnceLock;

use fancy_regex::Regex as FRegex;
use md_curation::content_processor::details::common as details_common;
use regex::Regex;
use serde::Serialize;
use walkdir::WalkDir;

use crate::llm::proofreader::guards::canonical_sandhi_skeleton;
use crate::sanskrit::hyphenator::token_map::{
    apply_hyphenation_map, build_validated_hyphenation_map, collect_long_unsplit_devanagari_tokens,
};

pub const VP_EXTRA_PM_TITLE: &str = "विश्वास-प्रस्तुतिः - अधिकः पाठः (पालिमारु-पाठः)";
pub const PM_MULA_TITLE: &str = "मूलम् (पालिमारु-पाठः)";

fn extra_pair_re() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| {
        let pat = format!(
            r"(?s)(<details open><summary>{}</summary>\s*)(.*?)(\s*</details>\s*<details><summary>सर्वाष् टीकाः</summary>.*?<details><summary>{}</summary>\s*)(.*?)(\s*</details>)",
            regex::escape(VP_EXTRA_PM_TITLE),
            regex::escape(PM_MULA_TITLE)
        );
        FRegex::new(&pat).unwrap()
    })
}

fn sarva_tag_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\(सर्व[^)]*\)").unwrap())
}

fn missing_fn_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\[\^missing\]").unwrap())
}

fn clean_pm_text(s: &str) -> String {
    missing_fn_re().replace_all(s, "").into_owned()
}

#[derive(Debug, Clone, Serialize, Default, PartialEq, Eq)]
pub struct PmApplyReport {
    pub accepted_keys: usize,
    pub rejected_keys: usize,
    pub files_checked: usize,
    pub files_modified: usize,
    pub blocks_modified: usize,
    pub token_replacements: usize,
    pub unbalanced: usize,
}

fn iter_non_index_md(sarva_dir: &Path) -> Vec<std::path::PathBuf> {
    let mut paths: Vec<std::path::PathBuf> = WalkDir::new(sarva_dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| {
            e.file_type().is_file()
                && e.path().extension().and_then(|s| s.to_str()) == Some("md")
                && e.path().file_name().and_then(|s| s.to_str()) != Some("_index.md")
        })
        .map(|e| e.into_path())
        .collect();
    paths.sort();
    paths
}

/// Collect unique long unsplit Devanāgarī tokens -> sample verse line across PM extra blocks.
pub fn collect_long_tokens_in_extra_pm_blocks(
    sarva_dir: &Path,
    min_slp1_chars: usize,
) -> Result<BTreeMap<String, String>, String> {
    let mut toks: BTreeMap<String, String> = BTreeMap::new();
    for p in iter_non_index_md(sarva_dir) {
        let txt = fs::read_to_string(&p).map_err(|e| e.to_string())?;
        if !txt.contains(VP_EXTRA_PM_TITLE) {
            continue;
        }
        for cap in extra_pair_re().captures_iter(&txt).flatten() {
            let vp = cap.get(2).map(|m| m.as_str().trim()).unwrap_or("");
            for tok in collect_long_unsplit_devanagari_tokens(vp, min_slp1_chars) {
                if !toks.contains_key(&tok) {
                    let line = vp
                        .lines()
                        .map(str::trim)
                        .find(|ln| ln.contains(&tok))
                        .unwrap_or(vp)
                        .to_string();
                    toks.insert(tok, line);
                }
            }
        }
    }
    Ok(toks)
}

/// Apply a (validated) token hyphenation map to PM extra blocks with skeleton & tag-balance guards.
pub fn apply_token_map_to_extra_pm_blocks(
    sarva_dir: &Path,
    token_map: &HashMap<String, String>,
    validate: bool,
    apply: bool,
) -> Result<PmApplyReport, String> {
    let (vetted, rejected_len) = if validate {
        let excluded = HashSet::new();
        let (v, r) = build_validated_hyphenation_map(token_map, &excluded, false, true, None);
        (v, r.len())
    } else {
        let v: HashMap<String, String> = token_map
            .iter()
            .filter(|(k, v)| !k.is_empty() && *v != *k)
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        (v, 0)
    };

    let mut rep = PmApplyReport {
        accepted_keys: vetted.len(),
        rejected_keys: rejected_len,
        ..Default::default()
    };

    for p in iter_non_index_md(sarva_dir) {
        let txt = fs::read_to_string(&p).map_err(|e| e.to_string())?;
        if !txt.contains(VP_EXTRA_PM_TITLE) {
            continue;
        }
        rep.files_checked += 1;

        let mut file_updated_blocks = 0usize;
        let mut out = String::with_capacity(txt.len());
        let mut last = 0usize;
        for cap in extra_pair_re().captures_iter(&txt).flatten() {
            let m0 = cap.get(0).unwrap();
            out.push_str(&txt[last..m0.start()]);
            let g1 = cap.get(1).unwrap().as_str();
            let old_vp = cap.get(2).unwrap().as_str().trim();
            let g3 = cap.get(3).unwrap().as_str();
            let mula = cap.get(4).unwrap().as_str().trim();
            let g5 = cap.get(5).unwrap().as_str();

            let clean_mula = sarva_tag_re()
                .replace_all(&clean_pm_text(mula), "")
                .trim()
                .to_string();
            let (new_vp, n_tok) = apply_hyphenation_map(old_vp, &vetted);
            let new_vp = new_vp.trim().to_string();
            if !new_vp.is_empty()
                && new_vp != old_vp
                && canonical_sandhi_skeleton(&clean_mula) == canonical_sandhi_skeleton(&new_vp)
            {
                file_updated_blocks += 1;
                rep.token_replacements += n_tok;
                out.push_str(&format!("{g1}{new_vp}{g3}{mula}{g5}"));
            } else {
                out.push_str(m0.as_str());
            }
            last = m0.end();
        }
        out.push_str(&txt[last..]);

        if file_updated_blocks > 0 {
            if !details_common::has_balanced_details(&out, false) {
                rep.unbalanced += 1;
            } else {
                rep.files_modified += 1;
                rep.blocks_modified += file_updated_blocks;
                if apply {
                    fs::write(&p, out).map_err(|e| e.to_string())?;
                }
            }
        }
    }

    Ok(rep)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn collect_and_apply_pm_extra_tokens() {
        let dir = tempdir().unwrap();
        let fp = dir.path().join("01.md");
        let md = format!(
            "+++\ntitle=\"01\"\n+++\n\n<details open><summary>{VP_EXTRA_PM_TITLE}</summary>\n\n\
             सत्यव्रतधर्मराजमहाबलेन च\n</details>\n<details><summary>सर्वाष् टीकाः</summary>\n\n\
             <details><summary>{PM_MULA_TITLE}</summary>\n\n\
             सत्यव्रतधर्मराजमहाबलेन च\n</details>\n</details>\n"
        );
        fs::write(&fp, md).unwrap();

        let toks = collect_long_tokens_in_extra_pm_blocks(dir.path(), 15).unwrap();
        assert!(toks.contains_key("सत्यव्रतधर्मराजमहाबलेन"));

        let mut map = HashMap::new();
        map.insert(
            "सत्यव्रतधर्मराजमहाबलेन".to_string(),
            "सत्य-व्रत-धर्म-राज-महा-बलेन".to_string(),
        );
        let rep = apply_token_map_to_extra_pm_blocks(dir.path(), &map, true, true).unwrap();
        assert_eq!(rep.files_modified, 1);
        assert_eq!(rep.blocks_modified, 1);
        assert_eq!(rep.unbalanced, 0);
        let updated = fs::read_to_string(&fp).unwrap();
        assert!(updated.contains("सत्य-व्रत-धर्म-राज-महा-बलेन च"));
    }
}
