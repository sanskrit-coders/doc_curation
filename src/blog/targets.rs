//! Blog/mag archive target lists, formerly hard-coded in
//! `doc_curation_projects/blog/from_html.py` (deleted). Canonical data file:
//! `doc_curation_projects/blog/targets.toml`; run via
//! `doc-curation blog dump-targets --config <file> --section <name>`.

use serde::Deserialize;
use std::path::{Path, PathBuf};

use super::{blogspot, rss, substack, wordpress};
use crate::scraping::misc_sites::sambhashana_sandesha;

pub const SECTIONS: &[&str] = &[
    "wordpress",
    "wordpress-monthly",
    "blogspot",
    "rss",
    "substack",
    "substack-fix",
    "mags",
    "word-clouds",
];

fn default_true() -> bool {
    true
}

#[derive(Debug, Deserialize, Default)]
pub struct BlogTargets {
    #[serde(default)]
    pub base_path: PathBuf,
    #[serde(default)]
    pub word_cloud_stop_words: Vec<String>,
    #[serde(default)]
    pub word_cloud_dest_path: Option<String>,
    #[serde(default)]
    pub word_clouds: Vec<PathTarget>,
    #[serde(default)]
    pub wordpress: Vec<UrlTarget>,
    #[serde(default)]
    pub wordpress_monthly: Vec<MonthlyTarget>,
    #[serde(default)]
    pub blogspot: Vec<UrlTarget>,
    #[serde(default)]
    pub rss: Vec<UrlTarget>,
    #[serde(default)]
    pub substack: Vec<SubstackTarget>,
    #[serde(default)]
    pub mags: Vec<MagTarget>,
}

#[derive(Debug, Deserialize)]
pub struct PathTarget {
    pub src_path: PathBuf,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UrlTarget {
    pub url: String,
    pub dir_path: PathBuf,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct MonthlyTarget {
    pub url: String,
    pub dir_path: PathBuf,
    #[serde(default)]
    pub init_year_month: Option<String>,
    #[serde(default)]
    pub final_year_month: Option<String>,
    #[serde(default)]
    pub reverse: Option<bool>,
    #[serde(default)]
    pub delay_secs: Option<f64>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SubstackTarget {
    pub urls: Vec<String>,
    pub dir_path: PathBuf,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct MagTarget {
    pub years: Vec<usize>,
    pub dir_path: PathBuf,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub note: Option<String>,
}

impl BlogTargets {
    pub fn from_toml_str(text: &str) -> Result<Self, String> {
        toml::from_str(text).map_err(|e| format!("parsing blog targets TOML: {e}"))
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("reading {}: {e}", path.display()))?;
        Self::from_toml_str(&text)
    }

    /// Join `base_path` unless `path` is absolute.
    pub fn resolve(&self, path: &Path) -> PathBuf {
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.base_path.join(path)
        }
    }

    fn enabled_counts(&self) -> Vec<(&'static str, usize, usize)> {
        let c = |total: usize, enabled: usize| (total, enabled);
        let mut out = Vec::new();
        let (t, e) = c(
            self.wordpress.len(),
            self.wordpress.iter().filter(|x| x.enabled).count(),
        );
        out.push(("wordpress", t, e));
        let (t, e) = c(
            self.wordpress_monthly.len(),
            self.wordpress_monthly.iter().filter(|x| x.enabled).count(),
        );
        out.push(("wordpress-monthly", t, e));
        let (t, e) = c(
            self.blogspot.len(),
            self.blogspot.iter().filter(|x| x.enabled).count(),
        );
        out.push(("blogspot", t, e));
        let (t, e) = c(self.rss.len(), self.rss.iter().filter(|x| x.enabled).count());
        out.push(("rss", t, e));
        let (t, e) = c(
            self.substack.len(),
            self.substack.iter().filter(|x| x.enabled).count(),
        );
        out.push(("substack", t, e));
        let (t, e) = c(self.mags.len(), self.mags.iter().filter(|x| x.enabled).count());
        out.push(("mags", t, e));
        let (t, e) = c(
            self.word_clouds.len(),
            self.word_clouds.iter().filter(|x| x.enabled).count(),
        );
        out.push(("word-clouds", t, e));
        out
    }

    pub fn list_summary(&self) -> String {
        let mut s = format!("base_path = {}\n", self.base_path.display());
        for (name, total, enabled) in self.enabled_counts() {
            s.push_str(&format!("{name}: {enabled}/{total} enabled\n"));
        }
        s
    }

    /// Run one enabled section. `substack-fix` quarantines duplicates to
    /// `/tmp/opencode/substack_duplicates` (as the old Python runner did).
    pub fn dump_section(&self, section: &str, dry_run: bool) -> Result<(), String> {
        match section {
            "wordpress" => {
                for t in self.wordpress.iter().filter(|t| t.enabled) {
                    let dir = self.resolve(&t.dir_path);
                    eprintln!("wordpress {} -> {}", t.url, dir.display());
                    wordpress::scrape_index(&t.url, &dir, dry_run);
                }
            }
            "wordpress-monthly" => {
                for t in self.wordpress_monthly.iter().filter(|t| t.enabled) {
                    let dir = self.resolve(&t.dir_path);
                    eprintln!("wordpress-monthly {} -> {}", t.url, dir.display());
                    wordpress::scrape_monthly_indexes(
                        &t.url,
                        &dir,
                        t.reverse.unwrap_or(true),
                        t.init_year_month.as_deref(),
                        t.final_year_month.as_deref(),
                        t.delay_secs,
                        dry_run,
                    );
                }
            }
            "blogspot" => {
                for t in self.blogspot.iter().filter(|t| t.enabled) {
                    let dir = self.resolve(&t.dir_path);
                    eprintln!("blogspot {} -> {}", t.url, dir.display());
                    blogspot::scrape_index(&t.url, &dir, dry_run, None, false);
                }
            }
            "rss" => {
                for t in self.rss.iter().filter(|t| t.enabled) {
                    let dir = self.resolve(&t.dir_path);
                    eprintln!("rss {} -> {}", t.url, dir.display());
                    let n = rss::scrape(&t.url, &dir, dry_run)?;
                    eprintln!("  wrote {n} new post(s)");
                }
            }
            "substack" => {
                for t in self.substack.iter().filter(|t| t.enabled) {
                    let dir = self.resolve(&t.dir_path);
                    eprintln!("substack {:?} -> {}", t.urls, dir.display());
                    substack::scrape_free_articles_from_index_anchors(&t.urls, &dir, dry_run)?;
                }
            }
            "substack-fix" => {
                for t in self.substack.iter().filter(|t| t.enabled) {
                    let dir = self.resolve(&t.dir_path);
                    eprintln!("substack-fix {:?} -> {}", t.urls, dir.display());
                    let stats = substack::fix_archive(
                        &t.urls,
                        &dir,
                        dry_run,
                        Some(Path::new("/tmp/opencode/substack_duplicates")),
                    )?;
                    eprintln!("  {stats:?}");
                }
            }
            "mags" => {
                for t in self.mags.iter().filter(|t| t.enabled) {
                    let dest = self.resolve(&t.dir_path);
                    for year in &t.years {
                        if dry_run {
                            eprintln!("mags (dry-run) {year} -> {}", dest.display());
                        } else {
                            eprintln!("mags {year} -> {}", dest.display());
                            sambhashana_sandesha::dump_year(*year, &dest)?;
                        }
                    }
                }
            }
            "word-clouds" => {
                return Err(
                    "word-clouds has no Rust runner; use md_curation Python \
                     library.dump_word_cloud with word_cloud_stop_words / \
                     word_cloud_dest_path from the targets TOML (as in \
                     mail_stream_dumper.py)"
                        .to_string(),
                );
            }
            other => {
                return Err(format!(
                    "unknown section {other:?}; expected one of {}",
                    SECTIONS.join(", ")
                ));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
base_path = "/tmp/base"
word_cloud_stop_words = ["https", "Source"]

[[word_clouds]]
src_path = "weblogs/a"

[[wordpress]]
url = "https://example.com/index-of-all-posts/"
dir_path = "weblogs/ex"

[[wordpress]]
url = "https://old.example.com/"
dir_path = "weblogs/old"
enabled = false
note = "gone"

[[wordpress_monthly]]
url = "https://gn.example.com/WordPress/"
dir_path = "weblogs/gnxp"
init_year_month = "2025/07"
reverse = false
delay_secs = 30.0

[[rss]]
url = "https://example.medium.com/"
dir_path = "weblogs/med"

[[substack]]
urls = ["https://a.substack.com/archive?sort=new", "https://b.substack.com/archive?sort=new"]
dir_path = "weblogs/ab"

[[mags]]
years = [2023, 2024]
dir_path = "mags/x"
"#;

    #[test]
    fn test_parse_and_resolve() {
        let t = BlogTargets::from_toml_str(SAMPLE).unwrap();
        assert_eq!(t.wordpress.len(), 2);
        assert_eq!(t.wordpress.iter().filter(|x| x.enabled).count(), 1);
        assert_eq!(
            t.resolve(Path::new("weblogs/ex")),
            PathBuf::from("/tmp/base/weblogs/ex")
        );
        assert_eq!(
            t.resolve(Path::new("/abs/path")),
            PathBuf::from("/abs/path")
        );
        let m = &t.wordpress_monthly[0];
        assert_eq!(m.reverse, Some(false));
        assert_eq!(m.delay_secs, Some(30.0));
        assert_eq!(m.init_year_month.as_deref(), Some("2025/07"));
        assert_eq!(t.substack[0].urls.len(), 2);
        assert_eq!(t.mags[0].years, vec![2023, 2024]);
        assert!(t.list_summary().contains("wordpress: 1/2 enabled"));
        assert!(t.list_summary().contains("substack: 1/1 enabled"));
    }

    #[test]
    fn test_unknown_and_word_cloud_sections_error() {
        let t = BlogTargets::from_toml_str(SAMPLE).unwrap();
        assert!(t.dump_section("nope", true).is_err());
        let e = t.dump_section("word-clouds", true).unwrap_err();
        assert!(e.contains("no Rust runner"), "{e}");
    }
}
