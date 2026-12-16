//! Port of `doc_curation.llm.proofreader.block_auditor`.
//! Pure checks ported; git-show subprocess fetch stays in Python glue.

use fancy_regex::Regex as FRegex;
use regex::Regex;
use std::sync::OnceLock;

use md_curation::content_processor::details::common as md_details;
use md_curation::content_processor::section_helper;

// validator is Python-side; we keep VP integrity checks simple here or in shell.
use super::guards::canonical_sandhi_skeleton;

fn re_f(p: &str) -> FRegex { FRegex::new(p).unwrap() }
fn re_r(p: &str) -> Regex { Regex::new(p).unwrap() }

fn svara_re() -> &'static FRegex { static R: OnceLock<FRegex> = OnceLock::new(); R.get_or_init(|| re_f(r"[\u0951-\u0954\u1cd0-\u1cff]")) }
fn non_letter_re() -> &'static FRegex { static R: OnceLock<FRegex> = OnceLock::new(); R.get_or_init(|| re_f(r"[^अ-हऀ-ॿa-zA-Z]")) }
fn halant_hyph_vow_re() -> &'static FRegex { static R: OnceLock<FRegex> = OnceLock::new(); R.get_or_init(|| re_f(r"\S*्[-–][आअइईउऊएऐओऔ]\S*")) }

pub const DEFAULT_HEADING_TITLE_PATTERN: &str = r"(?:ध्यायः|दशकः|प्रपाठकः|काण्डम्|अनुवाकः)";
pub const DEFAULT_COLOPHON_PATTERNS: &[&str] = &["इति शुक्लयजुः"];

#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct VipraMulaAuditReport {
    pub total_blocks: usize,
    pub tag_unbalanced: bool,
    pub validator_issues: Vec<(usize, String)>,
    pub vp_integrity_issues: Vec<(usize, Vec<String>)>,
    pub source_diff: Option<(usize, usize)>,
    pub colophons_inside_blocks: Vec<(usize, String)>,
    pub orphan_danda_starts: Vec<(usize, String)>,
    pub avagraha_diffs: Vec<(usize, usize, usize, String)>,
    pub skeleton_diffs: Vec<(usize, String, String)>,
    pub halant_hyph_vowels: Vec<(usize, String)>,
    pub short_multiline_vp_lines: Vec<(usize, usize, String, String)>,
    pub giant_blocks: Vec<(usize, usize, usize, String)>,
}

impl VipraMulaAuditReport {
    pub fn ok(&self) -> bool {
        !self.tag_unbalanced
            && self.validator_issues.is_empty()
            && self.vp_integrity_issues.is_empty()
            && self.source_diff.is_none()
            && self.colophons_inside_blocks.is_empty()
            && self.avagraha_diffs.is_empty()
            && self.halant_hyph_vowels.is_empty()
    }
}

fn char_len(s: &str) -> usize { s.chars().count() }
fn prefix_chars(s: &str, n: usize) -> String { s.chars().take(n).collect() }

/// Extract (vp_body, mula_body) pairs from clusters even when extra layers intervene.
pub fn extract_vipra_mula_pairs(md_text: &str) -> Vec<(String, String)> {
    let (_preamble, clusters, _postamble, mula_bodies) = super::interleave_helper::parse_markdown_clusters(md_text);
    let mut pairs: Vec<(String, String)> = Vec::new();
    for (cl, mu) in clusters.iter().zip(mula_bodies.iter()) {
        let vp_raw = cl.get("vp").cloned().unwrap_or_default();
        let vp_blocks = md_details::parse_details(&vp_raw, Some(r"विश्वास-प्रस्तुतिः.*"), false, false, false, false).unwrap_or_default();
        let vp_body = if !vp_blocks.is_empty() { vp_blocks[0].body.clone() } else { String::new() };
        pairs.push((vp_body, mu.trim().to_string()));
    }
    pairs
}

fn strip_heading_prefix(rendered: &str) -> String {
    // Mirrors section_helper.strip_headings with min_level=2,max_level=2,title_pattern=DEFAULT_HEADING_TITLE_PATTERN,remove_prefix_only=true
    // Simple implementation: remove heading lines matching pattern at level 2.
    let mut out = String::new();
    for line in rendered.lines() {
        let is_h2 = line.starts_with("## ") && !line.starts_with("### ");
        if is_h2 {
            let title = line[3..].trim();
            if Regex::new(DEFAULT_HEADING_TITLE_PATTERN).unwrap().is_match(title) {
                // remove this line (prefix-only)
                continue;
            }
        }
        out.push_str(line);
        out.push('\n');
    }
    // preserve original trailing newline behavior loosely
    if !rendered.ends_with('\n') && out.ends_with('\n') { out.pop(); }
    out
}

/// Verify rendered_md preserves source_md characters across bare headings & मूलम्.
pub fn check_source_roundtrip(
    rendered_md: &str,
    source_md: &str,
    heading_prefix_re: Option<&str>,
    strip_source_glosses: bool,
) -> Option<(usize, usize)> {
    let mut parts: Vec<String> = Vec::new();
    let spans = md_details::split_details_and_gaps(rendered_md, false, false).unwrap_or_default();
    for (blk, seg) in spans {
        if let Some(b) = blk {
            if b.title == "मूलम्" || b.title.starts_with("मूलम् ") {
                parts.push(b.body);
            }
        } else {
            parts.push(seg);
        }
    }
    let joined = parts.join("");
    let reconstructed = if let Some(pat) = heading_prefix_re {
        re_f(pat).replace_all(&joined, "").to_string()
    } else {
        strip_heading_prefix(&joined)
    };
    let cmp_src = if strip_source_glosses {
        re_f(r"\+\+\+\([^)]*\)\+\+\+").replace_all(source_md, "").to_string()
    } else {
        source_md.to_string()
    };
    let a: String = re_f(r"\s+").replace_all(&cmp_src, "").to_string();
    let b: String = re_f(r"\s+").replace_all(&reconstructed, "").to_string();
    if a == b { None } else { Some((a.chars().count(), b.chars().count())) }
}

pub fn audit_vipra_mula_blocks(
    rendered_md: &str,
    source_md: Option<&str>,
    colophon_patterns: &[String],
    max_vp_chars: usize,
    max_mula_dandas: usize,
) -> VipraMulaAuditReport {
    let mut rep = VipraMulaAuditReport::default();
    let details_open = rendered_md.matches("<details").count();
    let details_close = rendered_md.matches("</details>").count();
    let summary_open = rendered_md.matches("<summary>").count();
    let summary_close = rendered_md.matches("</summary>").count();
    rep.tag_unbalanced = (details_open != details_close) || (summary_open != summary_close) || !md_details::has_balanced_details(rendered_md, false);
    // validator_issues left empty here; Python shell may enrich if needed.
    if let Some(src) = source_md {
        rep.source_diff = check_source_roundtrip(rendered_md, src, None, true);
    }
    let pairs = extract_vipra_mula_pairs(rendered_md);
    rep.total_blocks = pairs.len();
    let colophons: Vec<String> = if colophon_patterns.is_empty() { DEFAULT_COLOPHON_PATTERNS.iter().map(|s| s.to_string()).collect() } else { colophon_patterns.to_vec() };

    for (bi, (vp, mu)) in pairs.iter().enumerate() {
        // VP integrity issues left to Python shell / validator layer.
        if colophons.iter().any(|pat| mu.contains(pat) || vp.contains(pat)) {
            rep.colophons_inside_blocks.push((bi, prefix_chars(mu, 120)));
        }
        if mu.trim_start().starts_with('॥') {
            rep.orphan_danda_starts.push((bi, prefix_chars(mu, 120)));
        }
        let danda_count = re_f(r"[।॥]").find_iter(mu).count();
        if char_len(vp) >= max_vp_chars || danda_count >= max_mula_dandas {
            rep.giant_blocks.push((bi, char_len(vp), danda_count, prefix_chars(mu, 140)));
        }
        let vp_clean = svara_re().replace_all(vp, "").to_string();
        let mu_clean = svara_re().replace_all(mu, "").to_string();
        if !vp.is_empty() && canonical_sandhi_skeleton(&vp_clean) != canonical_sandhi_skeleton(&mu_clean) {
            rep.skeleton_diffs.push((bi, prefix_chars(vp, 120), prefix_chars(mu, 120)));
        }
        let vp_ava = vp_clean.matches('ऽ').count();
        let mu_ava = mu_clean.matches('ऽ').count();
        if !vp.is_empty() && vp_ava != mu_ava {
            rep.avagraha_diffs.push((bi, vp_ava, mu_ava, prefix_chars(vp, 140)));
        }
        for m in re_f(r"\S*्[-–][आअइईउऊएऐओऔ]\S*").find_iter(vp) {
            if let Ok(m) = m { rep.halant_hyph_vowels.push((bi, m.as_str().to_string())); }
        }
        let lines: Vec<String> = vp.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
        if lines.len() >= 2 {
            for (li, ln) in lines.iter().enumerate() {
                let lets = non_letter_re().replace_all(ln, "").chars().count();
                let stripped_ref = re_f(r"[०-९0-9()\s]+$").replace(ln, "").to_string();
                let ends_danda = re_f(r"[।॥]$").is_match(&stripped_ref).unwrap_or(false);
                if (lets <= 10 && !ends_danda) || lets <= 6 {
                    rep.short_multiline_vp_lines.push((bi, li, ln.clone(), prefix_chars(vp, 160)));
                }
            }
        }
    }
    rep
}

pub fn audit_vipra_mula_dir(
    dir_path: &std::path::Path,
    source_dir: Option<&std::path::Path>,
    git_repo: Option<&std::path::Path>,
    git_rel_dir: Option<&str>,
    file_pattern: &str,
    colophon_patterns: &[String],
) -> serde_json::Value {
    let mut files: Vec<std::path::PathBuf> = curation_utils::file_helper::glob_paths(dir_path, file_pattern)
        .unwrap_or_default()
        .into_iter()
        .filter(|p| p.is_file())
        .collect();
    files.sort();
    let mut total_blocks = 0usize;
    let mut failed_files = Vec::new();
    let mut reports = serde_json::Map::new();
    for p in &files {
        let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or("").to_string();
        let src: Option<String> = if let Some(sd) = source_dir {
            let sp = sd.join(&fname);
            if sp.is_file() { std::fs::read_to_string(sp).ok() } else { None }
        } else if let (Some(repo), Some(rel)) = (git_repo, git_rel_dir) {
            std::process::Command::new("git")
                .arg("-C")
                .arg(repo)
                .args(["show", &format!("HEAD:{rel}/{fname}")])
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        } else {
            None
        };
        let txt = std::fs::read_to_string(p).unwrap_or_default();
        let rep = audit_vipra_mula_blocks(&txt, src.as_deref(), colophon_patterns, 500, 6);
        total_blocks += rep.total_blocks;
        if !rep.ok() {
            failed_files.push(fname.clone());
        }
        if let Ok(v) = serde_json::to_value(&rep) {
            reports.insert(fname, v);
        }
    }
    serde_json::json!({
        "files": files.len(),
        "total_blocks": total_blocks,
        "failed_files": failed_files,
        "reports": reports,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn test_extract_pairs_empty() {
        let pairs = extract_vipra_mula_pairs("no details");
        assert!(pairs.is_empty());
    }
}
