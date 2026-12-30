//! Validation and structural diagnostics for KS & MS split/accented Markdown files
//! ported from `doc_curation_projects/veda/yajuH/ks_ms/pipeline.py`.

use std::fs;
use std::path::Path;
use std::sync::OnceLock;

use md_curation::content_processor::details::common::{has_balanced_details, parse_details};
use regex::Regex;
use walkdir::WalkDir;

pub const DEFAULT_MS_SARVA_ROOT: &str =
    "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/maitrAyaNIyam/saMhitA/sarva-prastutiH";
pub const DEFAULT_KS_SCHROEDER_ROOT: &str =
    "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/kAThakam/kaTha-kapiShTalAH/saMhitA/mUlam/schroeder";
pub const DEFAULT_KS_SARVA_ROOT: &str =
    "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/kAThakam/kaTha-kapiShTalAH/saMhitA/sarva-prastutiH";

fn re_forbidden_tag() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\*(?:TA|EK)\*").unwrap())
}
fn re_zero_count() -> &'static fancy_regex::Regex {
    static R: OnceLock<fancy_regex::Regex> = OnceLock::new();
    R.get_or_init(|| {
        fancy_regex::Regex::new(r"\*(?:TS|RV|TB|TK|AV|SB-M|SB-K|VS-M|VS-K|MS|KS)\*-0(?![/\d])").unwrap()
    })
}
fn re_bare_corpus() -> &'static fancy_regex::Regex {
    static R: OnceLock<fancy_regex::Regex> = OnceLock::new();
    R.get_or_init(|| {
        fancy_regex::Regex::new(r"\*(?:TS|RV|TB|TK|AV|SB-M|SB-K|VS-M|VS-K|MS|KS)\*(?!-\d)").unwrap()
    })
}
fn re_zero_abbrev() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[\u{0905}-\u{0939}][\u{093e}-\u{094d}\u{0901}-\u{0903}]*\u{0966}").unwrap())
}
fn re_qmark_arrow() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"→\s*\*\*\?\*\*").unwrap())
}
fn re_bad_accent_order() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[\u{0915}-\u{0939}][\u{1cd3}\u{1cd9}][\u{093e}-\u{094d}]").unwrap())
}

const BAD_BLOCK_STARTS: &[char] = &[
    'ा', 'ि', 'ी', 'ु', 'ू', 'ृ', 'ॄ', 'ॢ', 'ॣ', 'े', 'ै', 'ो', 'ौ', '्', 'ं', 'ः', 'ँ', '᳓', '᳙',
    '॑', '॒',
];

pub fn validate_rendered_markdown(md_text: &str) -> Vec<String> {
    let mut issues = Vec::new();
    if !has_balanced_details(md_text, false) {
        issues.push("unbalanced <details> tags".to_string());
    }
    for (idx, ln) in md_text.lines().enumerate() {
        let lno = idx + 1;
        let preview: String = ln.chars().take(80).collect();
        if ln.starts_with("- ") {
            if re_forbidden_tag().is_match(ln) {
                issues.push(format!("L{lno}: forbidden *TA*/*EK* tag: {preview}"));
            }
            if re_zero_count().is_match(ln).unwrap_or(false) {
                issues.push(format!("L{lno}: forbidden *-0 count: {preview}"));
            }
            if re_bare_corpus().is_match(ln).unwrap_or(false) {
                issues.push(format!("L{lno}: bare uncounted corpus tag: {preview}"));
            }
            if re_qmark_arrow().is_match(ln) {
                issues.push(format!("L{lno}: forbidden → **?**: {preview}"));
            }
            if re_zero_abbrev().is_match(ln) {
                issues.push(format!("L{lno}: digit-zero abbreviation (पा०): {preview}"));
            }
        }
        if re_bad_accent_order().is_match(ln) {
            issues.push(format!("L{lno}: malformed consonant+accent+matra order: {preview}"));
        }
    }
    for blk in parse_details(md_text, Some(r"(?:मूलम्|विश्वास-प्रस्तुतिः.*)"), false, true, false, true)
        .unwrap_or_default()
    {
        if let Some(first) = blk.body.chars().next() {
            if BAD_BLOCK_STARTS.contains(&first) {
                let snip: String = blk.body.chars().take(40).collect();
                issues.push(format!("bad block start in {}: {snip:?}", blk.title));
            }
        }
    }
    issues
}

pub fn audit_ks_ms_tree(root: &Path) -> (usize, usize, Vec<(String, Vec<String>)>) {
    let mut checked = 0usize;
    let mut total_issues = 0usize;
    let mut bad_files = Vec::new();
    for ent in WalkDir::new(root).into_iter().filter_map(|e| e.ok()) {
        let fp = ent.path();
        let fname = fp.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if !ent.file_type().is_file() || !fname.ends_with(".md") || fname == "_index.md" {
            continue;
        }
        checked += 1;
        if let Ok(txt) = fs::read_to_string(fp) {
            let iss = validate_rendered_markdown(&txt);
            if !iss.is_empty() {
                total_issues += iss.len();
                bad_files.push((fp.to_string_lossy().into_owned(), iss));
            }
        }
    }
    (checked, total_issues, bad_files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_malformed_accent_and_zero_count() {
        let md = "+++\ntitle = \"01\"\n+++\n<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nक᳓िम्\n</details>\n<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n- किम् (*TS*-0)\n</details>\n";
        let iss = validate_rendered_markdown(md);
        assert!(iss.iter().any(|s| s.contains("*-0 count")));
        assert!(iss.iter().any(|s| s.contains("malformed consonant+accent+matra")));
    }
}
