//! Pure-Rust Geni.com family-tree scraper, query engine, and dossier matcher.
//!
//! Uses `colab_cdp` (`chrome-agent` CDP WebSocket) to reuse an authenticated
//! Geni.com browser session, runs BFS over `/list` + `/profile/hovercard` +
//! `/flash/fetch_tree` while capping specified non-brāhmaṇa in-law branches
//! (e.g. Ravi Mallikarjuniah's lineage) at a configurable hop depth, and saves
//! a normalized, queryable genealogy JSON dataset.

use chrono::Utc;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use regex::Regex;
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;
use walkdir::WalkDir;

use crate::colab_cdp::{
    close_target, ensure_chrome_agent, open_target, CdpSession, DEFAULT_CDP_URL,
};

pub const DEFAULT_GENI_ROOT_URL: &str = "https://www.geni.com/family-tree/index/6000000001408151471";

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct GeniPerson {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub middle_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gender: Option<String>,
    #[serde(default)]
    pub deceased: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub birth: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub birth_year: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub death: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub death_year: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rel_to_root: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rel_to_spouse: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub immediate_family_text: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parents: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spouses: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub siblings: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub managed_by: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub privacy: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capped_branch_hop: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct GeniUnion {
    pub union_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub partners: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GeniGenealogy {
    pub root_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spouse_root_id: Option<String>,
    pub scraped_at: String,
    pub total_people: usize,
    pub people: BTreeMap<String, GeniPerson>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unions: Vec<GeniUnion>,
}

/// Load a `GeniGenealogy` from `.toml.gz`, `.toml`, or `.json` based on filename extension.
pub fn load_genealogy(path: &Path) -> Result<GeniGenealogy, String> {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if name.ends_with(".toml.gz") {
        let bytes = fs::read(path).map_err(|e| format!("Failed reading {}: {e}", path.display()))?;
        let mut dec = GzDecoder::new(&bytes[..]);
        let mut raw = String::new();
        dec.read_to_string(&mut raw)
            .map_err(|e| format!("Failed gunzipping {}: {e}", path.display()))?;
        toml::from_str::<GeniGenealogy>(&raw)
            .map_err(|e| format!("Failed parsing TOML {}: {e}", path.display()))
    } else if name.ends_with(".toml") {
        let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
        toml::from_str::<GeniGenealogy>(&raw)
            .map_err(|e| format!("Failed parsing TOML {}: {e}", path.display()))
    } else {
        let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
        serde_json::from_str::<GeniGenealogy>(&raw)
            .map_err(|e| format!("Failed parsing JSON {}: {e}", path.display()))
    }
}

/// Save a `GeniGenealogy` as `.toml.gz`, `.toml`, or `.json` based on filename extension.
pub fn save_genealogy(gen: &GeniGenealogy, path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if name.ends_with(".toml.gz") {
        let toml_str = toml::to_string_pretty(gen).map_err(|e| e.to_string())?;
        let mut enc = GzEncoder::new(Vec::new(), Compression::best());
        enc.write_all(toml_str.as_bytes())
            .map_err(|e| e.to_string())?;
        let gz = enc.finish().map_err(|e| e.to_string())?;
        fs::write(path, gz).map_err(|e| e.to_string())
    } else if name.ends_with(".toml") {
        let toml_str = toml::to_string_pretty(gen).map_err(|e| e.to_string())?;
        fs::write(path, toml_str).map_err(|e| e.to_string())
    } else {
        let json_str = serde_json::to_string_pretty(gen).map_err(|e| e.to_string())?;
        fs::write(path, json_str).map_err(|e| e.to_string())
    }
}

#[derive(Debug, Clone)]
pub struct GeniScrapeOptions {
    pub root_id: String,
    pub spouse_root_id: Option<String>,
    pub cdp_url: String,
    pub out_path: PathBuf,
    pub cache_path: Option<PathBuf>,
    pub capped_seeds: Vec<String>,
    pub capped_name_patterns: Vec<String>,
    pub capped_max_hops: usize,
    pub max_profiles: usize,
    pub fetch_tree_hubs: usize,
}

impl Default for GeniScrapeOptions {
    fn default() -> Self {
        Self {
            root_id: "6000000001408151471".to_string(),
            spouse_root_id: Some("6000000008176366845".to_string()),
            cdp_url: DEFAULT_CDP_URL.to_string(),
            out_path: PathBuf::from("/tmp/opencode/geni_genealogy.json"),
            cache_path: None,
            capped_seeds: vec![
                "6000000012581896354".to_string(), // Ravi Mallikarjuniah
                "6000000001203485048".to_string(), // Sheriff HMA
                "6000000001203483529".to_string(), // Vijaya Ayesha Sheriff
                "6000000114337989841".to_string(), // Adam Mooz
                "6000000001980673090".to_string(), // John Sazy
                "4192310056260075149".to_string(), // David Skinner
                "6000000219424384825".to_string(), // Eric Winkler
                "6000000104752048038".to_string(), // John Lian
                "6000000009846852337".to_string(), // Mary O'Shaughnessy
                "6000000009846877202".to_string(), // Martin O'Shaughnessy
                "6000000029620782114".to_string(), // Richard Miller
                "6000000000253978911".to_string(), // Elizabeth
                "6000000000955841411".to_string(), // Tolani (Sindhi)
                "6000000000955841404".to_string(), // Poirier
                "302690334440005597".to_string(),  // Raxit Kagalwala
            ],
            capped_name_patterns: vec![],
            capped_max_hops: 2,
            max_profiles: 100_000,
            fetch_tree_hubs: 30,
        }
    }
}

fn decode_basic_html_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    s.replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&apos;", "'")
        .replace("&quot;", "\"")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct ParsedFamilyLinks {
    pub parents: Vec<String>,
    pub spouses: Vec<String>,
    pub children: Vec<String>,
    pub siblings: Vec<String>,
    pub names: HashMap<String, String>,
}

fn push_unique(vec: &mut Vec<String>, id: String) {
    if !id.is_empty() && !vec.contains(&id) {
        vec.push(id);
    }
}

/// Parse Geni hovercard `family` HTML snippet into categorized profile-ID edges.
pub fn parse_hovercard_family(family_html: &str) -> ParsedFamilyLinks {
    let mut out = ParsedFamilyLinks::default();
    if family_html.trim().is_empty() {
        return out;
    }
    static RE_BR: OnceLock<Regex> = OnceLock::new();
    let re_br = RE_BR.get_or_init(|| Regex::new(r"(?i)<br\s*/?>").unwrap());
    static RE_TAG: OnceLock<Regex> = OnceLock::new();
    let re_tag = RE_TAG.get_or_init(|| Regex::new(r"<[^>]+>").unwrap());
    let link_sel = Selector::parse("a[data-profile-id], a[href*='/people/']").unwrap();
    static RE_HREF_ID: OnceLock<Regex> = OnceLock::new();
    let re_href_id = RE_HREF_ID.get_or_init(|| Regex::new(r"/(\d{6,})(?:\?|$)").unwrap());

    for raw_clause in re_br.split(family_html) {
        let plain = re_tag.replace_all(raw_clause, " ");
        let lower = plain.trim().to_ascii_lowercase();
        if lower.is_empty() {
            continue;
        }
        let bucket = if lower.starts_with("son of")
            || lower.starts_with("daughter of")
            || lower.starts_with("child of")
            || lower.starts_with("adopted son of")
            || lower.starts_with("adopted daughter of")
            || lower.starts_with("adopted child of")
            || lower.starts_with("foster son of")
            || lower.starts_with("foster daughter of")
        {
            "parents"
        } else if lower.starts_with("husband of")
            || lower.starts_with("wife of")
            || lower.starts_with("partner of")
            || lower.starts_with("widow of")
            || lower.starts_with("widower of")
            || lower.starts_with("former husband of")
            || lower.starts_with("former wife of")
            || lower.starts_with("former partner of")
            || lower.starts_with("ex-husband of")
            || lower.starts_with("ex-wife of")
            || lower.starts_with("ex-partner of")
        {
            "spouses"
        } else if lower.starts_with("father of")
            || lower.starts_with("mother of")
            || lower.starts_with("parent of")
            || lower.starts_with("adoptive father of")
            || lower.starts_with("adoptive mother of")
            || lower.starts_with("adoptive parent of")
        {
            "children"
        } else if lower.starts_with("brother of")
            || lower.starts_with("sister of")
            || lower.starts_with("sibling of")
            || lower.starts_with("half brother of")
            || lower.starts_with("half sister of")
            || lower.starts_with("half-brother of")
            || lower.starts_with("half-sister of")
            || lower.starts_with("stepbrother of")
            || lower.starts_with("stepsister of")
            || lower.starts_with("step-brother of")
            || lower.starts_with("step-sister of")
        {
            "siblings"
        } else {
            ""
        };

        let frag = Html::parse_fragment(raw_clause);
        for a in frag.select(&link_sel) {
            let pid = a
                .value()
                .attr("data-profile-id")
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    a.value()
                        .attr("href")
                        .and_then(|h| re_href_id.captures(h))
                        .map(|c| c[1].to_string())
                });
            let Some(pid) = pid else { continue };
            let nm = decode_basic_html_entities(a.text().collect::<String>().trim());
            if !nm.is_empty() {
                out.names.entry(pid.clone()).or_insert(nm);
            }
            match bucket {
                "parents" => push_unique(&mut out.parents, pid),
                "spouses" => push_unique(&mut out.spouses, pid),
                "children" => push_unique(&mut out.children, pid),
                "siblings" => push_unique(&mut out.siblings, pid),
                _ => {}
            }
        }
    }
    out
}

/// Extract `(birth, birth_year, death, death_year)` from hovercard `descriptor`.
pub fn parse_descriptor(desc: &str) -> (Option<String>, Option<String>, Option<String>, Option<String>) {
    static RE_TAG: OnceLock<Regex> = OnceLock::new();
    let re_tag = RE_TAG.get_or_init(|| Regex::new(r"<[^>]+>").unwrap());
    let plain = re_tag.replace_all(desc, " ");
    let clean = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.is_empty() {
        return (None, None, None, None);
    }
    static RE_BIRTH: OnceLock<Regex> = OnceLock::new();
    let re_birth = RE_BIRTH.get_or_init(|| {
        Regex::new(r"(?i)Birth:\s*(.+?)(?:\s+(?:Death|Burial|Immediate Family|Managed by):|$)").unwrap()
    });
    static RE_DEATH: OnceLock<Regex> = OnceLock::new();
    let re_death = RE_DEATH.get_or_init(|| {
        Regex::new(r"(?i)Death:\s*(.+?)(?:\s+(?:Burial|Immediate Family|Managed by):|$)").unwrap()
    });
    static RE_YEAR: OnceLock<Regex> = OnceLock::new();
    let re_year = RE_YEAR.get_or_init(|| Regex::new(r"\b(\d{4})\b").unwrap());

    let birth = re_birth
        .captures(&clean)
        .map(|c| c[1].trim().to_string())
        .filter(|s| !s.is_empty());
    let death = re_death
        .captures(&clean)
        .map(|c| c[1].trim().to_string())
        .filter(|s| !s.is_empty());
    let birth_year = birth
        .as_deref()
        .and_then(|b| re_year.captures(b))
        .map(|c| c[1].to_string());
    let death_year = death
        .as_deref()
        .and_then(|d| re_year.captures(d))
        .map(|c| c[1].to_string());
    (birth, birth_year, death, death_year)
}

fn normalize_rel(s: &str) -> Option<String> {
    let stripped = s
        .trim()
        .trim_start_matches("Relationship:")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if stripped.is_empty() {
        None
    } else {
        Some(stripped)
    }
}

fn upsert_hovercard_into_people(people: &mut BTreeMap<String, GeniPerson>, pid: &str, hc: &Value) {
    if hc.get("error").is_some() {
        return;
    }
    let name = decode_basic_html_entities(
        hc.get("name")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .trim(),
    );
    let gender = hc
        .get("gender")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let data_attrs = hc.get("data_attrs").and_then(|v| v.as_str()).unwrap_or("");
    let deceased = data_attrs.contains("data-deceased='true'")
        || data_attrs.contains("data-deceased=\"true\"");
    static RE_PRIVACY: OnceLock<Regex> = OnceLock::new();
    let re_privacy = RE_PRIVACY.get_or_init(|| Regex::new(r#"data-privacy=['"]([^'"]+)['"]"#).unwrap());
    let privacy = re_privacy
        .captures(data_attrs)
        .map(|c| c[1].to_string());
    let descriptor = hc.get("descriptor").and_then(|v| v.as_str()).unwrap_or("");
    let (birth, birth_year, death, death_year) = parse_descriptor(descriptor);
    let fam_html = hc.get("family").and_then(|v| v.as_str()).unwrap_or("");
    let parsed_fam = parse_hovercard_family(fam_html);

    let entry = people.entry(pid.to_string()).or_insert_with(|| GeniPerson {
        id: pid.to_string(),
        name: name.clone(),
        url: format!("https://www.geni.com/people/p/{pid}"),
        ..Default::default()
    });
    if (entry.name.is_empty() || entry.name == "<private>" || entry.name.contains("&#")) && !name.is_empty() {
        entry.name = name;
    }
    if gender.is_some() {
        entry.gender = gender;
    }
    if deceased {
        entry.deceased = true;
    }
    if entry.privacy.is_none() {
        entry.privacy = privacy;
    }
    if entry.birth.is_none() {
        entry.birth = birth;
    }
    if entry.birth_year.is_none() {
        entry.birth_year = birth_year;
    }
    if entry.death.is_none() {
        entry.death = death;
    }
    if entry.death_year.is_none() {
        entry.death_year = death_year;
    }
    for p in &parsed_fam.parents {
        push_unique(&mut entry.parents, p.clone());
    }
    for s in &parsed_fam.spouses {
        push_unique(&mut entry.spouses, s.clone());
    }
    for c in &parsed_fam.children {
        push_unique(&mut entry.children, c.clone());
    }
    for sib in &parsed_fam.siblings {
        push_unique(&mut entry.siblings, sib.clone());
    }
    for (linked_id, linked_name) in parsed_fam.names {
        people.entry(linked_id.clone()).or_insert_with(|| GeniPerson {
            id: linked_id.clone(),
            name: linked_name,
            url: format!("https://www.geni.com/people/p/{linked_id}"),
            ..Default::default()
        });
    }
    // Symmetrize immediate edges for this node
    let (pars, sps, chs, sibs) = {
        let p = &people[pid];
        (p.parents.clone(), p.spouses.clone(), p.children.clone(), p.siblings.clone())
    };
    for x in pars {
        if let Some(m) = people.get_mut(&x) {
            push_unique(&mut m.children, pid.to_string());
        }
    }
    for x in sps {
        if let Some(m) = people.get_mut(&x) {
            push_unique(&mut m.spouses, pid.to_string());
        }
    }
    for x in chs {
        if let Some(m) = people.get_mut(&x) {
            push_unique(&mut m.parents, pid.to_string());
        }
    }
    for x in sibs {
        if let Some(m) = people.get_mut(&x) {
            push_unique(&mut m.siblings, pid.to_string());
        }
    }
}

fn upsert_tree_node_into_people(people: &mut BTreeMap<String, GeniPerson>, prid: &str, n: &Value) {
    let nm_clean = decode_basic_html_entities(
        n.get("nm")
            .and_then(|x| x.as_str())
            .unwrap_or_default()
            .trim(),
    );
    let entry = people.entry(prid.to_string()).or_insert_with(|| GeniPerson {
        id: prid.to_string(),
        name: nm_clean.clone(),
        url: format!("https://www.geni.com/people/p/{prid}"),
        ..Default::default()
    });
    if (entry.name.is_empty() || entry.name == "<private>" || entry.name.contains("&#"))
        && !nm_clean.is_empty()
    {
        entry.name = nm_clean;
    }
    if entry.first_name.is_none() {
        entry.first_name = n
            .get("fn")
            .and_then(|x| x.as_str())
            .map(decode_basic_html_entities)
            .filter(|s| !s.is_empty());
    }
    if entry.middle_name.is_none() {
        entry.middle_name = n
            .get("mn")
            .and_then(|x| x.as_str())
            .map(decode_basic_html_entities)
            .filter(|s| !s.is_empty());
    }
    if entry.last_name.is_none() {
        entry.last_name = n
            .get("ln")
            .and_then(|x| x.as_str())
            .map(decode_basic_html_entities)
            .filter(|s| !s.is_empty());
    }
    if entry.gender.is_none() {
        entry.gender = n
            .get("g")
            .and_then(|x| x.as_str())
            .map(|s| s.to_string())
            .filter(|s| !s.is_empty());
    }
    if entry.birth_year.is_none() {
        entry.birth_year = n
            .get("dob_y")
            .and_then(|x| x.as_str())
            .map(|s| s.to_string())
            .filter(|s| !s.is_empty());
    }
    if entry.death_year.is_none() {
        entry.death_year = n
            .get("dod_y")
            .and_then(|x| x.as_str())
            .map(|s| s.to_string())
            .filter(|s| !s.is_empty());
    }
    if !entry.deceased && entry.death_year.is_some() {
        entry.deceased = true;
    }
    if entry.location.is_none() {
        entry.location = n
            .get("birtc")
            .and_then(|x| x.as_str())
            .map(|s| s.to_string())
            .filter(|s| !s.is_empty());
    }
}

fn wire_union_into_people(
    people: &mut BTreeMap<String, GeniPerson>,
    partners: &[String],
    children: &[String],
) {
    for i in 0..partners.len() {
        for j in 0..partners.len() {
            if i != j {
                if let Some(p) = people.get_mut(&partners[i]) {
                    push_unique(&mut p.spouses, partners[j].clone());
                }
            }
        }
        for c in children {
            if let Some(p) = people.get_mut(&partners[i]) {
                push_unique(&mut p.children, c.clone());
            }
            if let Some(ch) = people.get_mut(c) {
                push_unique(&mut ch.parents, partners[i].clone());
            }
        }
    }
    for i in 0..children.len() {
        for j in 0..children.len() {
            if i != j {
                if let Some(ch) = people.get_mut(&children[i]) {
                    push_unique(&mut ch.siblings, children[j].clone());
                }
            }
        }
    }
}

/// Merge an existing `/tmp/opencode/geni_cache.json`-shaped JSON into `GeniGenealogy`.
pub fn build_genealogy_from_cache_value(
    val: &Value,
    root_id: &str,
    spouse_root_id: Option<&str>,
) -> GeniGenealogy {
    let mut people: BTreeMap<String, GeniPerson> = BTreeMap::new();

    if let Some(list_obj) = val.get("list_profiles").and_then(|v| v.as_object()) {
        for (pid, row) in list_obj {
            let name = row
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .trim()
                .to_string();
            let url_rel = row
                .get("url")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .trim();
            let url = if url_rel.starts_with("http") {
                url_rel.to_string()
            } else if !url_rel.is_empty() {
                format!("https://www.geni.com{url_rel}")
            } else {
                format!("https://www.geni.com/people/p/{pid}")
            };
            let details: Vec<String> = row
                .get("details")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
                        .filter(|s| !s.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            let location = details.last().cloned();
            let rel_to_root = row
                .get("rel_to_vishvas")
                .or_else(|| row.get("rel_to_root"))
                .and_then(|v| v.as_str())
                .and_then(normalize_rel);
            let rel_to_spouse = row
                .get("rel_to_shruthi")
                .or_else(|| row.get("rel_to_spouse"))
                .and_then(|v| v.as_str())
                .and_then(normalize_rel);
            let immediate_family_text = row
                .get("immediate_family_text")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let managed_by = row
                .get("managed_by")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let privacy = row
                .get("privacy")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let deceased = row.get("deceased").and_then(|v| v.as_bool()).unwrap_or(false);

            people.insert(
                pid.clone(),
                GeniPerson {
                    id: pid.clone(),
                    name,
                    url,
                    deceased,
                    location,
                    rel_to_root,
                    rel_to_spouse,
                    immediate_family_text,
                    managed_by,
                    privacy,
                    ..Default::default()
                },
            );
        }
    }

    if let Some(hcs) = val.get("hovercards").and_then(|v| v.as_object()) {
        for (pid, hc) in hcs {
            upsert_hovercard_into_people(&mut people, pid, hc);
        }
    }

    // Merge structured tree_nodes (`fn`, `mn`, `ln`, `dob_y`, `dod_y`, `birtc`) and unions (`resolved_unions` preferred; legacy `tree_unions` fallback).
    let mut nid_to_prid: HashMap<i64, String> = HashMap::new();
    if let Some(tnodes) = val.get("tree_nodes").and_then(|v| v.as_object()) {
        for (prid, n) in tnodes {
            if let Some(nid) = n.get("n").and_then(|x| x.as_i64()) {
                nid_to_prid.insert(nid, prid.clone());
            }
            upsert_tree_node_into_people(&mut people, prid, n);
        }
    }

    let mut unions = Vec::new();
    let mut wire_union = |uid: String, status: Option<String>, partners: Vec<String>, children: Vec<String>| {
        if partners.is_empty() && children.is_empty() {
            return;
        }
        wire_union_into_people(&mut people, &partners, &children);
        unions.push(GeniUnion {
            union_id: uid,
            status,
            partners,
            children,
        });
    };

    let has_resolved_unions = val
        .get("resolved_unions")
        .and_then(|v| v.as_object())
        .is_some_and(|m| !m.is_empty());
    if has_resolved_unions {
        if let Some(runions) = val.get("resolved_unions").and_then(|v| v.as_object()) {
            for (uid, u) in runions {
                let partners: Vec<String> = u
                    .get("partners")
                    .and_then(|x| x.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|v| v.as_str().map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_default();
                let children: Vec<String> = u
                    .get("children")
                    .and_then(|x| x.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|v| v.as_str().map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_default();
                if (uid == "-1" || uid == "p:") && partners.is_empty() && children.len() > 15 {
                    continue;
                }
                let status = u
                    .get("status")
                    .and_then(|x| x.as_str())
                    .map(|s| s.to_string());
                wire_union(uid.clone(), status, partners, children);
            }
        }
    } else if let Some(tunions) = val.get("tree_unions").and_then(|v| v.as_object()) {
        for (uid, u) in tunions {
            let partners: Vec<String> = u
                .get("p")
                .and_then(|x| x.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_i64())
                        .filter_map(|nid| nid_to_prid.get(&nid).cloned())
                        .collect()
                })
                .unwrap_or_default();
            let children: Vec<String> = u
                .get("c")
                .and_then(|x| x.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_i64())
                        .filter_map(|nid| nid_to_prid.get(&nid).cloned())
                        .collect()
                })
                .unwrap_or_default();
            let status = u
                .get("t")
                .and_then(|x| x.as_str())
                .map(|s| s.to_string());
            wire_union(uid.clone(), status, partners, children);
        }
    }

    // Symmetrize parent/child/spouse/sibling edges across hovercard links
    let snapshot: Vec<(String, Vec<String>, Vec<String>, Vec<String>, Vec<String>)> = people
        .iter()
        .map(|(id, p)| {
            (
                id.clone(),
                p.parents.clone(),
                p.spouses.clone(),
                p.children.clone(),
                p.siblings.clone(),
            )
        })
        .collect();
    for (id, parents, spouses, children, siblings) in snapshot {
        for pid in parents {
            if let Some(p) = people.get_mut(&pid) {
                push_unique(&mut p.children, id.clone());
            }
        }
        for sid in spouses {
            if let Some(s) = people.get_mut(&sid) {
                push_unique(&mut s.spouses, id.clone());
            }
        }
        for cid in children {
            if let Some(c) = people.get_mut(&cid) {
                push_unique(&mut c.parents, id.clone());
            }
        }
        for bid in siblings {
            if let Some(b) = people.get_mut(&bid) {
                push_unique(&mut b.siblings, id.clone());
            }
        }
    }

    GeniGenealogy {
        root_id: root_id.to_string(),
        spouse_root_id: spouse_root_id.map(|s| s.to_string()),
        scraped_at: Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        total_people: people.len(),
        people,
        unions,
    }
}

fn is_capped_seed_or_name(
    pid: &str,
    person: Option<&GeniPerson>,
    capped_seeds: &HashSet<String>,
    capped_patterns: &[String],
) -> bool {
    if capped_seeds.contains(pid) {
        return true;
    }
    if let Some(p) = person {
        let low = p.name.to_ascii_lowercase();
        if capped_patterns.iter().any(|pat| !pat.is_empty() && low.contains(pat)) {
            return true;
        }
    }
    false
}

fn unique_neighbor_count(p: &GeniPerson) -> usize {
    let mut set: HashSet<&str> = HashSet::new();
    for x in p
        .parents
        .iter()
        .chain(p.spouses.iter())
        .chain(p.children.iter())
        .chain(p.siblings.iter())
    {
        set.insert(x.as_str());
    }
    set.len()
}

fn hovercard_has_unlinked_text(fam_html: &str) -> bool {
    if fam_html.contains(" other") {
        return true;
    }
    static RE_A: OnceLock<Regex> = OnceLock::new();
    let re_a = RE_A.get_or_init(|| Regex::new(r"(?is)<a\b[^>]*>.*?</a>").unwrap());
    static RE_TAG: OnceLock<Regex> = OnceLock::new();
    let re_tag = RE_TAG.get_or_init(|| Regex::new(r"<[^>]+>").unwrap());
    static RE_KW: OnceLock<Regex> = OnceLock::new();
    let re_kw = RE_KW.get_or_init(|| {
        Regex::new(r"(?i)\b(adopted|foster|adoptive|former|half|step|son|daughter|child|husband|wife|partner|widow|widower|ex|father|mother|parent|brother|sister|sibling|stepbrother|stepsister|of|and)\b").unwrap()
    });
    static RE_WORD: OnceLock<Regex> = OnceLock::new();
    let re_word = RE_WORD.get_or_init(|| Regex::new(r"[A-Za-z]{2,}").unwrap());
    let no_links = re_a.replace_all(fam_html, " ");
    let no_tags = re_tag.replace_all(&no_links, " ");
    let decoded = decode_basic_html_entities(&no_tags);
    let no_kw = re_kw.replace_all(&decoded, " ");
    re_word.is_match(&no_kw)
}

fn json_id_str(v: &Value) -> Option<String> {
    if let Some(s) = v.as_str() {
        let t = s.trim();
        if !t.is_empty() {
            return Some(t.to_string());
        }
    }
    if let Some(n) = v.as_i64() {
        return Some(n.to_string());
    }
    if let Some(n) = v.as_u64() {
        return Some(n.to_string());
    }
    None
}

fn merge_fetch_tree_into_cache(
    cache_val: &mut Value,
    tree_resp: &Value,
    people_opt: Option<&mut BTreeMap<String, GeniPerson>>,
) -> (usize, Vec<String>) {
    let mut people_opt = people_opt;
    let Some(tree) = tree_resp.get("tree") else {
        return (0, Vec::new());
    };
    let nodes = tree
        .get("nodes")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let unions = tree
        .get("unions")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let mut local_nid_to_prid: HashMap<i64, String> = HashMap::new();
    let mut added_nodes = 0usize;
    let mut touched_ids: Vec<String> = Vec::new();

    if cache_val.get("tree_nodes").is_none() {
        cache_val["tree_nodes"] = serde_json::json!({});
    }
    if let Some(tnodes) = cache_val.get_mut("tree_nodes").and_then(|v| v.as_object_mut()) {
        for n in &nodes {
            let Some(prid) = n.get("pr_id").and_then(json_id_str) else {
                continue;
            };
            if let Some(nid) = n.get("n").and_then(|v| v.as_i64()) {
                local_nid_to_prid.insert(nid, prid.clone());
            }
            let is_new = !tnodes.contains_key(&prid);
            if is_new {
                added_nodes += 1;
            }
            let entry_val = tnodes
                .entry(prid.clone())
                .or_insert_with(|| serde_json::json!({"pr_id": prid}));
            let is_non_ph = n.get("nt").and_then(|v| v.as_str()) != Some("ph");
            if let Some(obj) = entry_val.as_object_mut() {
                if is_non_ph {
                    if n.get("nt").is_none() {
                        obj.remove("nt");
                    }
                    if n.get("cids").is_none() {
                        obj.remove("cids");
                    }
                    if n.get("p").is_none() {
                        obj.remove("p");
                    }
                }
                for k in ["pr_id", "nm", "fn", "mn", "ln", "g", "dob_y", "dod_y", "birtc", "l", "stub", "c", "cids", "p", "nt"] {
                    let Some(nv) = n.get(k) else { continue };
                    let old_s = obj.get(k).and_then(|v| v.as_str()).unwrap_or("");
                    let new_s = nv.as_str().unwrap_or("");
                    let should_update = if !obj.contains_key(k) {
                        true
                    } else if matches!(k, "nm" | "fn" | "mn" | "ln") {
                        (old_s.is_empty() || old_s == "<private>") && !new_s.is_empty() && new_s != "<private>"
                    } else if matches!(k, "g" | "dob_y" | "dod_y" | "birtc") {
                        old_s.is_empty() && !new_s.is_empty()
                    } else if k == "stub" {
                        nv.as_i64() == Some(0)
                    } else if matches!(k, "cids" | "p" | "nt") {
                        is_non_ph || old_s.is_empty()
                    } else {
                        false
                    };
                    if should_update {
                        obj.insert(k.to_string(), nv.clone());
                    }
                }
                if let Some(ref mut people) = people_opt {
                    upsert_tree_node_into_people(people, &prid, &Value::Object(obj.clone()));
                }
            }
            touched_ids.push(prid);
        }
    }

    if cache_val.get("resolved_unions").is_none() {
        cache_val["resolved_unions"] = serde_json::json!({});
    }
    if let Some(runions) = cache_val.get_mut("resolved_unions").and_then(|v| v.as_object_mut()) {
        for u in &unions {
            let partners: Vec<String> = u
                .get("p")
                .and_then(|x| x.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_i64())
                        .filter_map(|nid| local_nid_to_prid.get(&nid).cloned())
                        .collect()
                })
                .unwrap_or_default();
            let children: Vec<String> = u
                .get("c")
                .and_then(|x| x.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_i64())
                        .filter_map(|nid| local_nid_to_prid.get(&nid).cloned())
                        .collect()
                })
                .unwrap_or_default();
            if partners.is_empty() && children.is_empty() {
                continue;
            }
            if let Some(ref mut people) = people_opt {
                wire_union_into_people(people, &partners, &children);
            }
            let status = u.get("t").and_then(|x| x.as_str()).map(str::to_string);
            let m_key = u
                .get("m")
                .and_then(json_id_str)
                .filter(|s| !s.is_empty() && s != "-1" && s != "0")
                .unwrap_or_else(|| {
                    let mut ps = partners.clone();
                    ps.sort();
                    if !ps.is_empty() {
                        format!("p:{}", ps.join(","))
                    } else {
                        let mut cs = children.clone();
                        cs.sort();
                        format!("c:{}", cs.join(","))
                    }
                });
            let entry = runions.entry(m_key).or_insert_with(|| {
                serde_json::json!({
                    "status": status,
                    "partners": [],
                    "children": [],
                })
            });
            if let Some(obj) = entry.as_object_mut() {
                if obj.get("status").and_then(|v| v.as_str()).is_none() {
                    if let Some(st) = &status {
                        obj.insert("status".to_string(), Value::String(st.clone()));
                    }
                }
                let p_arr = obj
                    .entry("partners")
                    .or_insert_with(|| Value::Array(Vec::new()))
                    .as_array_mut()
                    .unwrap();
                for p in &partners {
                    if !p_arr.iter().any(|x| x.as_str() == Some(p.as_str())) {
                        p_arr.push(Value::String(p.clone()));
                    }
                }
                let c_arr = obj
                    .entry("children")
                    .or_insert_with(|| Value::Array(Vec::new()))
                    .as_array_mut()
                    .unwrap();
                for c in &children {
                    if !c_arr.iter().any(|x| x.as_str() == Some(c.as_str())) {
                        c_arr.push(Value::String(c.clone()));
                    }
                }
            }
        }
    }
    (added_nodes, touched_ids)
}

fn needs_fetch_tree_priority(
    pid: &str,
    opts: &GeniScrapeOptions,
    cache_val: &Value,
    gen: &GeniGenealogy,
    fetched_trees: &HashSet<String>,
) -> Option<u8> {
    if fetched_trees.contains(pid) {
        return None;
    }
    if pid == opts.root_id || opts.spouse_root_id.as_deref() == Some(pid) {
        return Some(0);
    }
    let p_opt = gen.people.get(pid);
    let known = p_opt.map(unique_neighbor_count).unwrap_or(0);
    let has_name = p_opt.is_some_and(|p| !p.name.is_empty());

    let tn = cache_val.get("tree_nodes").and_then(|v| v.get(pid));
    if tn.is_some_and(|t| t.get("cids").and_then(|v| v.as_str()).is_some_and(|s| !s.is_empty())) {
        return Some(0);
    }
    if !has_name || tn.is_some_and(|t| t.get("nt").and_then(|v| v.as_str()) == Some("ph")) {
        return Some(0);
    }
    if let Some(hc) = cache_val.get("hovercards").and_then(|v| v.get(pid)) {
        if hc.get("error").is_none() {
            let fam_html = hc.get("family").and_then(|v| v.as_str()).unwrap_or("");
            let fam_count = hc.get("family_count").and_then(|v| v.as_u64()).map(|n| n as usize);
            if fam_count.is_some_and(|fc| known < fc) || fam_html.contains(" other") {
                return Some(1);
            }
            // Hovercard already gave complete family + name and no cids -> no need for fetch_tree!
            if fam_count.is_some() {
                return None;
            }
        }
    }
    if let Some(t) = tn {
        if t.get("p").and_then(|v| v.as_str()) == Some("+") {
            let par_cnt = p_opt.map(|p| p.parents.len()).unwrap_or(0);
            if par_cnt == 0 {
                return Some(2);
            }
            if par_cnt < 2 {
                return Some(3);
            }
        }
        return None;
    }
    Some(2)
}

fn needs_fetch_tree(
    pid: &str,
    opts: &GeniScrapeOptions,
    cache_val: &Value,
    gen: &GeniGenealogy,
    fetched_trees: &HashSet<String>,
) -> bool {
    needs_fetch_tree_priority(pid, opts, cache_val, gen, fetched_trees).is_some()
}

fn open_geni_tree_session(cdp_url: &str, root_id: &str) -> Result<(String, CdpSession, String), String> {
    let target_url = format!("https://www.geni.com/family-tree/index/{root_id}");
    let target = open_target(cdp_url, &target_url)?;
    let tab_id = target.id.clone();
    let setup = (|| -> Result<(CdpSession, String), String> {
        let mut cdp = CdpSession::connect(&target.web_socket_debugger_url)?;
        cdp.call("Page.enable", serde_json::json!({}))?;
        cdp.call("Runtime.enable", serde_json::json!({}))?;
        std::thread::sleep(Duration::from_secs(5));

        let url_val = cdp.eval_js("location.href", false)?;
        let cur_url = url_val.as_str().unwrap_or("");
        if cur_url.contains("/login") || cur_url == "https://www.geni.com/" {
            return Err(format!(
                "Not logged into Geni.com in chrome-agent (landed on {cur_url}). Sign in first."
            ));
        }

        let ts_js = r#"(async () => {
            for (let i = 0; i < 25; i++) {
                const ft = performance.getEntriesByType('resource').map(x => x.name).find(u => u.includes('fetch_tree'));
                if (ft) {
                    const ts = new URL(ft).searchParams.get('treeSessionId');
                    if (ts) return ts;
                }
                await new Promise(r => setTimeout(r, 400));
            }
            return '';
        })()"#;
        let tree_session_id = cdp
            .eval_js(ts_js, true)?
            .as_str()
            .unwrap_or_default()
            .to_string();
        if tree_session_id.is_empty() {
            return Err("Could not obtain Geni treeSessionId from /family-tree/index page".into());
        }
        Ok((cdp, tree_session_id))
    })();
    match setup {
        Ok((cdp, ts)) => Ok((tab_id, cdp, ts)),
        Err(e) => {
            let _ = close_target(cdp_url, &tab_id);
            Err(e)
        }
    }
}

/// Perform full brāhmaṇa-branch BFS expansion over Geni hovercards and `/flash/fetch_tree` via CDP,
/// capping non-brāhmaṇa branches (`capped_seeds` / `capped_name_patterns`) at `capped_max_hops`.
pub fn scrape_geni_via_cdp(opts: &GeniScrapeOptions) -> Result<GeniGenealogy, String> {
    ensure_chrome_agent(&opts.cdp_url)?;

    let mut cache_val: Value = if let Some(cp) = &opts.cache_path {
        if cp.is_file() {
            serde_json::from_str(&fs::read_to_string(cp).map_err(|e| e.to_string())?)
                .unwrap_or_else(|_| serde_json::json!({}))
        } else {
            serde_json::json!({})
        }
    } else {
        serde_json::json!({})
    };

    for key in ["hovercards", "list_profiles", "tree_nodes", "tree_unions", "resolved_unions", "fetched_trees"] {
        if cache_val.get(key).is_none() {
            cache_val[key] = serde_json::json!({});
        }
    }

    let (mut tab_id, mut cdp, mut tree_session_id) =
        open_geni_tree_session(&opts.cdp_url, &opts.root_id)?;

    let res = (|| -> Result<GeniGenealogy, String> {
        eprintln!("Geni CDP: obtained treeSessionId={tree_session_id}");

        // Collect list_profiles from /list (max_family) + /list/ancestors + /list/descendants
        let mut ancestor_seeds = vec![opts.root_id.clone()];
        if let Some(sp) = &opts.spouse_root_id {
            ancestor_seeds.push(sp.clone());
        }
        let seed_lists_js = format!(
            r#"(async (seeds) => {{
                const rows = [];
                async function scrapeList(baseUrl, maxPages) {{
                    for (let page = 1; page <= maxPages; page++) {{
                        const sep = baseUrl.includes('?') ? '&' : '?';
                        const resp = await fetch(`${{baseUrl}}${{sep}}page=${{page}}&per_page=100`);
                        if (!resp.ok) break;
                        const html = await resp.text();
                        const doc = new DOMParser().parseFromString(html, 'text/html');
                        const trs = doc.querySelectorAll('tr.list_row:not(.mobile)');
                        if (!trs.length) break;
                        for (const tr of trs) {{
                            const pid = tr.dataset.profileId;
                            const a = tr.querySelector('td.name-area a[href*="/people/"]');
                            if (pid) rows.push({{pid, name: a ? a.textContent.trim() : '', href: a ? a.getAttribute('href') : ''}});
                        }}
                        if (trs.length < 100) break;
                    }}
                }}
                await scrapeList('/list?group=max_family', 30);
                for (const sid of seeds) {{
                    await scrapeList(`/list/ancestors/${{sid}}`, 10);
                    await scrapeList(`/list/descendants/${{sid}}`, 10);
                }}
                return JSON.stringify(rows);
            }})({})"#,
            serde_json::to_string(&ancestor_seeds).unwrap()
        );
        if let Ok(anc_val) = cdp.eval_js_with_timeout(&seed_lists_js, true, 90) {
            if let Some(raw) = anc_val.as_str() {
                if let Ok(arr) = serde_json::from_str::<Vec<Value>>(raw) {
                    if let Some(lp) = cache_val.get_mut("list_profiles").and_then(|v| v.as_object_mut()) {
                        for item in arr {
                            if let Some(pid) = item.get("pid").and_then(|v| v.as_str()) {
                                lp.entry(pid.to_string()).or_insert_with(|| {
                                    serde_json::json!({
                                        "profile_id": pid,
                                        "name": item.get("name").and_then(|v| v.as_str()).unwrap_or(""),
                                        "url": item.get("href").and_then(|v| v.as_str()).unwrap_or(""),
                                    })
                                });
                            }
                        }
                    }
                }
            }
        }

        let capped_seeds: HashSet<String> = opts.capped_seeds.iter().cloned().collect();
        let capped_pats: Vec<String> = opts
            .capped_name_patterns
            .iter()
            .map(|s| s.to_ascii_lowercase())
            .collect();

        let mut gen = build_genealogy_from_cache_value(
            &cache_val,
            &opts.root_id,
            opts.spouse_root_id.as_deref(),
        );

        let mut queue: VecDeque<(String, Option<usize>)> = VecDeque::new();
        let mut visited: HashSet<String> = HashSet::new();
        let mut enqueued: HashSet<String> = HashSet::new();

        if enqueued.insert(opts.root_id.clone()) {
            queue.push_back((opts.root_id.clone(), None));
        }
        if let Some(sp) = &opts.spouse_root_id {
            if enqueued.insert(sp.clone()) {
                queue.push_back((sp.clone(), None));
            }
        }
        let mut seed_ids: Vec<String> = cache_val
            .get("list_profiles")
            .and_then(|v| v.as_object())
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_default();
        seed_ids.sort_by_key(|pid| {
            let p = gen.people.get(pid);
            let rel_len = p
                .and_then(|x| x.rel_to_root.as_deref().or(x.rel_to_spouse.as_deref()))
                .map(str::len)
                .unwrap_or(999);
            (rel_len, pid.clone())
        });
        for pid in seed_ids {
            let p = gen.people.get(&pid);
            let is_capped = is_capped_seed_or_name(&pid, p, &capped_seeds, &capped_pats);
            if enqueued.insert(pid.clone()) {
                queue.push_back((pid, if is_capped { Some(0) } else { None }));
            }
        }

        let mut fetched_hovercards: HashSet<String> = cache_val["hovercards"]
            .as_object()
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_default();
        let mut fetched_trees: HashSet<String> = cache_val["fetched_trees"]
            .as_object()
            .map(|m| {
                m.iter()
                    .filter(|(_, v)| v.as_str() == Some("5000"))
                    .map(|(k, _)| k.clone())
                    .collect()
            })
            .unwrap_or_default();
        let mut pending_tree_check: Vec<(String, Option<usize>)> = Vec::new();
        let mut pending_tree_set: HashSet<String> = HashSet::new();
        let mut failed_trees: HashSet<String> = HashSet::new();
        let mut expanded_nodes: Vec<(String, Option<usize>)> = Vec::new();
        let mut batch_num = 0usize;

        while (!queue.is_empty() || !pending_tree_check.is_empty())
            && gen.people.len() < opts.max_profiles
        {
            let mut just_expanded: Vec<(String, Option<usize>)> = Vec::new();

            while let Some((pid, hop)) = queue.pop_front() {
                if !visited.insert(pid.clone()) {
                    continue;
                }
                if let Some(p) = gen.people.get_mut(&pid) {
                    if p.capped_branch_hop.is_none() {
                        p.capped_branch_hop = hop;
                    }
                }
                just_expanded.push((pid.clone(), hop));
                if just_expanded.len() >= 1000 {
                    break;
                }
            }

            for item in &just_expanded {
                let (pid, hop) = item;
                let p_opt = gen.people.get(pid);
                let effective_hop = if is_capped_seed_or_name(pid, p_opt, &capped_seeds, &capped_pats) {
                    Some(hop.unwrap_or(0))
                } else {
                    *hop
                };
                if effective_hop.is_some_and(|h| h >= opts.capped_max_hops) {
                    continue;
                }
                if !fetched_trees.contains(pid) && pending_tree_set.insert(pid.clone()) {
                    pending_tree_check.push((pid.clone(), effective_hop));
                }
                expanded_nodes.push((pid.clone(), effective_hop));
            }

            // Pick up to 4 prioritized nodes needing /flash/fetch_tree (with coords=-5000,-5000,5000,5000 -> 0 placeholders!)
            let mut prioritized_pending: Vec<(u8, String, Option<usize>)> = Vec::new();
            pending_tree_set.clear();
            for (pid, hop) in pending_tree_check.drain(..) {
                if let Some(prio) = needs_fetch_tree_priority(&pid, opts, &cache_val, &gen, &fetched_trees) {
                    if pending_tree_set.insert(pid.clone()) {
                        prioritized_pending.push((prio, pid, hop));
                    }
                }
            }
            prioritized_pending.sort_by_key(|(prio, _, _)| *prio);
            let mut to_fetch_tree: Vec<(String, Option<usize>)> = Vec::new();
            let mut still_pending: Vec<(String, Option<usize>)> = Vec::new();
            pending_tree_set.clear();
            for (_, pid, hop) in prioritized_pending {
                if to_fetch_tree.len() < 5 {
                    to_fetch_tree.push((pid, hop));
                } else if pending_tree_set.insert(pid.clone()) {
                    still_pending.push((pid, hop));
                }
            }
            pending_tree_check = still_pending;

            let mut touched_from_trees: Vec<String> = Vec::new();
            if !to_fetch_tree.is_empty() {
                let tree_ids: Vec<String> = to_fetch_tree.iter().map(|(id, _)| id.clone()).collect();
                let tree_js = format!(
                    r#"(async (ts, pids) => {{
                        const out = {{}};
                        await Promise.all(pids.map(async pid => {{
                            try {{
                                const r = await fetch(`/flash/fetch_tree?treeSessionId=${{encodeURIComponent(ts)}}&profile=${{pid}}&coords=-5000,-5000,5000,5000&format=json`, {{signal: AbortSignal.timeout(30000)}});
                                if (r.ok) out[pid] = await r.json();
                                else out[pid] = {{error: r.status}};
                            }} catch (e) {{
                                out[pid] = {{error: String(e)}};
                            }}
                        }}));
                        return JSON.stringify(out);
                    }})({}, {})"#,
                    serde_json::to_string(&tree_session_id).unwrap(),
                    serde_json::to_string(&tree_ids).unwrap()
                );
                match cdp.eval_js_with_timeout(&tree_js, true, 60) {
                    Ok(tval) => {
                        if let Some(raw_json) = tval.as_str() {
                            if let Ok(map) = serde_json::from_str::<serde_json::Map<String, Value>>(raw_json) {
                                for (pid, resp) in map {
                                    if resp.get("error").is_none() && resp.get("tree").is_some() {
                                        let (_, touched) = merge_fetch_tree_into_cache(
                                            &mut cache_val,
                                            &resp,
                                            Some(&mut gen.people),
                                        );
                                        touched_from_trees.extend(touched);
                                        if let Some(ft_obj) = cache_val.get_mut("fetched_trees").and_then(|v| v.as_object_mut()) {
                                            ft_obj.insert(pid.clone(), Value::String("5000".to_string()));
                                        }
                                        fetched_trees.insert(pid);
                                    } else {
                                        eprintln!("Geni BFS warning (fetch_tree {}): {:?}", pid, resp.get("error"));
                                        failed_trees.insert(pid);
                                    }
                                }
                            }
                        }
                    }
                    Err(err) => {
                        eprintln!("Geni BFS warning (fetch_tree batch): {err}");
                        if let Some(cp) = &opts.cache_path {
                            let _ = fs::write(cp, serde_json::to_string(&cache_val).unwrap_or_default());
                        }
                        if err.contains("closed") || err.contains("Connection reset") || err.contains("WebSocket") || err.contains("timed out") {
                            for (pid, hop) in to_fetch_tree.drain(..) {
                                if pending_tree_set.insert(pid.clone()) {
                                    pending_tree_check.push((pid, hop));
                                }
                            }
                            let _ = close_target(&opts.cdp_url, &tab_id);
                            std::thread::sleep(Duration::from_secs(2));
                            match open_geni_tree_session(&opts.cdp_url, &opts.root_id) {
                                Ok((new_tab, new_cdp, new_ts)) => {
                                    tab_id = new_tab;
                                    cdp = new_cdp;
                                    tree_session_id = new_ts;
                                    eprintln!("Geni CDP: reconnected fresh session treeSessionId={tree_session_id}");
                                }
                                Err(re) => {
                                    return Err(format!("Geni CDP reconnect failed after '{err}': {re}"));
                                }
                            }
                        } else {
                            std::thread::sleep(Duration::from_secs(2));
                        }
                    }
                }
            }

            // Enqueue neighbors of expanded & tree-touched nodes respecting non-brāhmaṇa hop limit (deduped via enqueued)
            let mut to_enqueue_from: Vec<(String, Option<usize>)> = std::mem::take(&mut expanded_nodes);
            to_enqueue_from.extend(to_fetch_tree.iter().cloned());
            for tid in touched_from_trees {
                if visited.contains(&tid) {
                    let h = gen.people.get(&tid).and_then(|p| p.capped_branch_hop);
                    to_enqueue_from.push((tid.clone(), h));
                    if !fetched_trees.contains(&tid) && !failed_trees.contains(&tid) && needs_fetch_tree(&tid, opts, &cache_val, &gen, &fetched_trees) {
                        if pending_tree_set.insert(tid.clone()) {
                            pending_tree_check.push((tid, h));
                        }
                    }
                }
            }
            for (pid, cur_hop) in to_enqueue_from {
                let p_opt = gen.people.get(&pid).cloned();
                let effective_hop = if is_capped_seed_or_name(&pid, p_opt.as_ref(), &capped_seeds, &capped_pats) {
                    Some(cur_hop.unwrap_or(0))
                } else {
                    cur_hop
                };
                if effective_hop.is_some_and(|h| h >= opts.capped_max_hops) {
                    continue;
                }
                let next_hop = effective_hop.map(|h| h + 1);
                if let Some(p) = p_opt {
                    for nb in p
                        .parents
                        .iter()
                        .chain(p.spouses.iter())
                        .chain(p.children.iter())
                        .chain(p.siblings.iter())
                    {
                        if !visited.contains(nb) && !enqueued.contains(nb) {
                            let nb_p = gen.people.get(nb);
                            let nb_hop = if is_capped_seed_or_name(nb, nb_p, &capped_seeds, &capped_pats) {
                                Some(0)
                            } else {
                                next_hop
                            };
                            if nb_hop.is_some_and(|h| h > opts.capped_max_hops) {
                                continue;
                            }
                            if enqueued.insert(nb.clone()) {
                                queue.push_back((nb.clone(), nb_hop));
                            }
                        }
                    }
                }
            }

            batch_num += 1;
            if !to_fetch_tree.is_empty() || batch_num % 10 == 0 {
                let runion_cnt = cache_val
                    .get("resolved_unions")
                    .and_then(|v| v.as_object())
                    .map(|m| m.len())
                    .unwrap_or(0);
                eprintln!(
                    "Geni BFS: hovercards={}, fetch_trees={}, people={}, unions={}, queue={}, pending_trees={}",
                    fetched_hovercards.len(),
                    fetched_trees.len(),
                    gen.people.len(),
                    runion_cnt,
                    queue.len(),
                    pending_tree_check.len()
                );
                if let Some(cp) = &opts.cache_path {
                    if batch_num % 10 == 0 || (queue.is_empty() && pending_tree_check.is_empty()) {
                        let _ = fs::write(cp, serde_json::to_string(&cache_val).unwrap_or_default());
                    }
                }
            }
        }

        // Fast optional hovercard pass only for named people missing birth/death or missing name? No: keep all cached hovercards,
        // and fetch hovercard ONLY for any node that still has empty name (in case fetch_tree missed it).
        let empty_name_ids: Vec<String> = gen
            .people
            .iter()
            .filter(|(pid, p)| p.name.is_empty() && !fetched_hovercards.contains(*pid))
            .map(|(pid, _)| pid.clone())
            .collect();
        if !empty_name_ids.is_empty() {
            for chunk in empty_name_ids.chunks(50) {
                let js = format!(
                    r#"(async (pids) => {{
                        const out = {{}};
                        for (let i = 0; i < pids.length; i += 10) {{
                            const c = pids.slice(i, i + 10);
                            await Promise.all(c.map(async pid => {{
                                try {{
                                    const r = await fetch(`/profile/hovercard?id=${{pid}}`, {{signal: AbortSignal.timeout(15000)}});
                                    if (r.ok) out[pid] = await r.json();
                                }} catch (_) {{}}
                            }}));
                        }}
                        return JSON.stringify(out);
                    }})({})"#,
                    serde_json::to_string(chunk).unwrap()
                );
                if let Ok(val) = cdp.eval_js_with_timeout(&js, true, 90) {
                    if let Some(raw_json) = val.as_str() {
                        if let Ok(map) = serde_json::from_str::<serde_json::Map<String, Value>>(raw_json) {
                            if let Some(hcs) = cache_val.get_mut("hovercards").and_then(|v| v.as_object_mut()) {
                                for (k, v) in map {
                                    hcs.insert(k.clone(), v);
                                    fetched_hovercards.insert(k);
                                }
                            }
                        }
                    }
                }
            }
        }

        if let Some(cp) = &opts.cache_path {
            let _ = fs::write(cp, serde_json::to_string(&cache_val).unwrap_or_default());
        }

        // Clean final full rebuild from cache_val so all unions/fields are identically normalized
        gen = build_genealogy_from_cache_value(
            &cache_val,
            &opts.root_id,
            opts.spouse_root_id.as_deref(),
        );
        // Tag capped_branch_hop cleanly and prune anything beyond max_hops from capped branches
        apply_capped_branch_tags(&mut gen, &capped_seeds, &capped_pats, opts.capped_max_hops);
        gen.total_people = gen.people.len();

        save_genealogy(&gen, &opts.out_path)?;

        Ok(gen)
    })();

    let _ = close_target(&opts.cdp_url, &tab_id);
    res
}

/// Propagate `capped_branch_hop` out from capped seeds via 2-pass BFS:
/// Pass 1: all nodes reachable from `root_id`/`spouse_root_id` without passing through `capped_seeds`/`capped_pats` are unrestricted (`None`).
/// Pass 2: from `capped_seeds`/`capped_pats` (excluding unrestricted nodes), walk up to `max_hops` and prune anything past `max_hops` not in unrestricted.
pub fn apply_capped_branch_tags(
    gen: &mut GeniGenealogy,
    capped_seeds: &HashSet<String>,
    capped_pats: &[String],
    max_hops: usize,
) {
    let mut unrestricted: HashSet<String> = HashSet::new();
    let mut uq: VecDeque<String> = VecDeque::new();
    for seed in [Some(gen.root_id.as_str()), gen.spouse_root_id.as_deref()]
        .into_iter()
        .flatten()
    {
        let p = gen.people.get(seed);
        if !is_capped_seed_or_name(seed, p, capped_seeds, capped_pats) {
            uq.push_back(seed.to_string());
        }
    }
    while let Some(id) = uq.pop_front() {
        if !unrestricted.insert(id.clone()) {
            continue;
        }
        if let Some(p) = gen.people.get(&id) {
            for nb in p
                .parents
                .iter()
                .chain(p.spouses.iter())
                .chain(p.children.iter())
                .chain(p.siblings.iter())
            {
                let nb_p = gen.people.get(nb);
                if !unrestricted.contains(nb)
                    && !is_capped_seed_or_name(nb, nb_p, capped_seeds, capped_pats)
                {
                    uq.push_back(nb.clone());
                }
            }
        }
    }

    let mut hop_q: VecDeque<(String, usize)> = VecDeque::new();
    let ids: Vec<String> = gen.people.keys().cloned().collect();
    for id in ids {
        let p = gen.people.get(&id);
        if is_capped_seed_or_name(&id, p, capped_seeds, capped_pats) && !unrestricted.contains(&id) {
            hop_q.push_back((id, 0));
        }
    }
    let mut seen: HashMap<String, usize> = HashMap::new();
    while let Some((id, h)) = hop_q.pop_front() {
        if unrestricted.contains(&id) {
            continue;
        }
        if let Some(&prev) = seen.get(&id) {
            if prev <= h {
                continue;
            }
        }
        seen.insert(id.clone(), h);
        if let Some(p) = gen.people.get(&id) {
            for nb in p
                .parents
                .iter()
                .chain(p.spouses.iter())
                .chain(p.children.iter())
                .chain(p.siblings.iter())
            {
                if !unrestricted.contains(nb) {
                    hop_q.push_back((nb.clone(), h + 1));
                }
            }
        }
    }

    let mut keep_ids: HashSet<String> = unrestricted;
    for (id, h) in &seen {
        if *h <= max_hops {
            keep_ids.insert(id.clone());
        }
    }
    for id in gen.people.keys().cloned().collect::<Vec<_>>() {
        if !keep_ids.contains(&id) {
            gen.people.remove(&id);
        } else if let Some(p) = gen.people.get_mut(&id) {
            p.capped_branch_hop = seen.get(&id).copied().filter(|&h| h <= max_hops);
            p.parents.retain(|x| keep_ids.contains(x));
            p.spouses.retain(|x| keep_ids.contains(x));
            p.children.retain(|x| keep_ids.contains(x));
            p.siblings.retain(|x| keep_ids.contains(x));
        }
    }
    gen.unions.retain(|u| {
        u.partners.iter().any(|x| keep_ids.contains(x))
            || u.children.iter().any(|x| keep_ids.contains(x))
    });
    for u in &mut gen.unions {
        u.partners.retain(|x| keep_ids.contains(x));
        u.children.retain(|x| keep_ids.contains(x));
    }
    gen.total_people = gen.people.len();
}

/// Resolve a query string (exact profile ID or case-insensitive name substring) to matching people.
pub fn find_people<'a>(gen: &'a GeniGenealogy, query: &str) -> Vec<&'a GeniPerson> {
    let q = query.trim();
    if let Some(exact) = gen.people.get(q) {
        return vec![exact];
    }
    let ql = q.to_ascii_lowercase();
    let mut hits: Vec<&GeniPerson> = gen
        .people
        .values()
        .filter(|p| p.name.to_ascii_lowercase().contains(&ql))
        .collect();
    hits.sort_by_key(|p| {
        let rel_len = p
            .rel_to_root
            .as_deref()
            .map(str::len)
            .unwrap_or(999);
        (rel_len, p.name.clone())
    });
    hits
}

/// Shortest kinship path between two profile IDs in `GeniGenealogy`.
pub fn shortest_kinship_path(
    gen: &GeniGenealogy,
    from_id: &str,
    to_id: &str,
) -> Option<Vec<(String, String)>> {
    if from_id == to_id {
        return Some(vec![(from_id.to_string(), "self".to_string())]);
    }
    let mut visited: HashSet<String> = HashSet::new();
    let mut parent_map: HashMap<String, (String, String)> = HashMap::new();
    let mut q: VecDeque<String> = VecDeque::new();
    visited.insert(from_id.to_string());
    q.push_back(from_id.to_string());

    while let Some(cur) = q.pop_front() {
        let Some(p) = gen.people.get(&cur) else {
            continue;
        };
        let mut edges: Vec<(&str, &str)> = Vec::new();
        for par in &p.parents {
            let lbl = match gen.people.get(par).and_then(|x| x.gender.as_deref()) {
                Some("m") => "father",
                Some("f") => "mother",
                _ => "parent",
            };
            edges.push((par.as_str(), lbl));
        }
        for sp in &p.spouses {
            let lbl = match gen.people.get(sp).and_then(|x| x.gender.as_deref()) {
                Some("m") => "husband",
                Some("f") => "wife",
                _ => "spouse",
            };
            edges.push((sp.as_str(), lbl));
        }
        for ch in &p.children {
            let lbl = match gen.people.get(ch).and_then(|x| x.gender.as_deref()) {
                Some("m") => "son",
                Some("f") => "daughter",
                _ => "child",
            };
            edges.push((ch.as_str(), lbl));
        }
        for sib in &p.siblings {
            let lbl = match gen.people.get(sib).and_then(|x| x.gender.as_deref()) {
                Some("m") => "brother",
                Some("f") => "sister",
                _ => "sibling",
            };
            edges.push((sib.as_str(), lbl));
        }
        for (nxt, lbl) in edges {
            if visited.insert(nxt.to_string()) {
                parent_map.insert(nxt.to_string(), (cur.clone(), lbl.to_string()));
                if nxt == to_id {
                    let mut path = Vec::new();
                    let mut trace = to_id.to_string();
                    while let Some((prev, edge_lbl)) = parent_map.get(&trace) {
                        path.push((trace.clone(), edge_lbl.clone()));
                        trace = prev.clone();
                    }
                    path.push((from_id.to_string(), "start".to_string()));
                    path.reverse();
                    return Some(path);
                }
                q.push_back(nxt.to_string());
            }
        }
    }
    None
}

/// Collect ancestors or descendants up to `max_depth`.
pub fn walk_lineage(
    gen: &GeniGenealogy,
    start_id: &str,
    ancestors: bool,
    max_depth: usize,
) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut q = VecDeque::new();
    seen.insert(start_id.to_string());
    q.push_back((start_id.to_string(), 0));
    while let Some((cur, d)) = q.pop_front() {
        if d >= max_depth {
            continue;
        }
        let Some(p) = gen.people.get(&cur) else {
            continue;
        };
        let next_ids = if ancestors { &p.parents } else { &p.children };
        for nxt in next_ids {
            if seen.insert(nxt.clone()) {
                out.push((d + 1, nxt.clone()));
                q.push_back((nxt.clone(), d + 1));
            }
        }
    }
    out
}

/// Render a readable summary for a person in `GeniGenealogy`.
pub fn format_person_summary(gen: &GeniGenealogy, p: &GeniPerson) -> String {
    let mut lines = Vec::new();
    lines.push(format!("{} [{}] ({})", p.name, p.id, p.url));
    if let Some(r) = &p.rel_to_root {
        lines.push(format!("  Relationship to root: {r}"));
    }
    if let Some(rs) = &p.rel_to_spouse {
        lines.push(format!("  Relationship to spouse: {rs}"));
    }
    if let Some(g) = &p.gender {
        lines.push(format!("  Gender: {g} | Deceased: {}", p.deceased));
    }
    if let Some(b) = &p.birth {
        lines.push(format!("  Birth: {b}"));
    } else if let Some(by) = &p.birth_year {
        lines.push(format!("  Birth year: {by}"));
    }
    if let Some(d) = &p.death {
        lines.push(format!("  Death: {d}"));
    } else if let Some(dy) = &p.death_year {
        lines.push(format!("  Death year: {dy}"));
    }
    if let Some(loc) = &p.location {
        lines.push(format!("  Location: {loc}"));
    }
    let resolve_names = |ids: &[String]| -> String {
        ids.iter()
            .map(|id| {
                gen.people
                    .get(id)
                    .map(|x| format!("{} [{}]", x.name, id))
                    .unwrap_or_else(|| id.clone())
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    if !p.parents.is_empty() {
        lines.push(format!("  Parents: {}", resolve_names(&p.parents)));
    }
    if !p.spouses.is_empty() {
        lines.push(format!("  Spouses: {}", resolve_names(&p.spouses)));
    }
    if !p.children.is_empty() {
        lines.push(format!("  Children: {}", resolve_names(&p.children)));
    }
    if !p.siblings.is_empty() {
        lines.push(format!("  Siblings: {}", resolve_names(&p.siblings)));
    }
    lines.join("\n")
}

#[derive(Debug, Clone, Serialize)]
pub struct JanahGeniMatch {
    pub file: String,
    pub title: String,
    pub family_unit: String,
    pub geni_id: String,
    pub geni_name: String,
    pub rel_to_root: Option<String>,
    pub parents: Vec<String>,
    pub spouses: Vec<String>,
    pub children: Vec<String>,
}

/// Cross-reference a `janaH/` dossier directory against a `GeniGenealogy` file.
pub fn match_janah_against_geni(
    gen: &GeniGenealogy,
    janah_dir: &Path,
) -> Result<Vec<JanahGeniMatch>, String> {
    let mut matches = Vec::new();
    let mut name_index: Vec<(String, String)> = Vec::new();
    for (id, p) in &gen.people {
        name_index.push((id.clone(), p.name.to_ascii_lowercase()));
    }

    for entry in WalkDir::new(janah_dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file() && e.path().extension().and_then(|s| s.to_str()) == Some("md"))
    {
        if entry.file_name().to_str() == Some("_index.md") {
            continue;
        }
        let Ok(raw) = fs::read_to_string(entry.path()) else {
            continue;
        };
        let Some(rest) = raw.strip_prefix("+++") else {
            continue;
        };
        let Some((fm_str, _)) = rest.split_once("+++") else {
            continue;
        };
        let Ok(fm) = toml::from_str::<toml::Value>(fm_str) else {
            continue;
        };
        let title = fm
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        let family_unit = fm
            .get("family_unit")
            .and_then(|v| v.as_str())
            .unwrap_or("standalone")
            .to_string();
        let mut candidate_terms: Vec<String> = Vec::new();
        if let Some(arr) = fm.get("other_names").and_then(|v| v.as_array()) {
            for x in arr {
                if let Some(s) = x.as_str() {
                    candidate_terms.push(s.to_ascii_lowercase());
                }
            }
        }
        if let Some(arr) = fm.get("google_contact_names").and_then(|v| v.as_array()) {
            for x in arr {
                if let Some(s) = x.as_str() {
                    candidate_terms.push(s.to_ascii_lowercase());
                }
            }
        }
        // Also transliterate Devanagari title to IAST/SLP1 ASCII stem for matching
        let title_iast = sanscript::transliterate(&title, sanscript::Scheme::Devanagari, sanscript::Scheme::Iast)
            .to_ascii_lowercase();
        let first_tok = title_iast
            .split(|c: char| !c.is_alphabetic())
            .next()
            .unwrap_or("")
            .trim_end_matches('ḥ')
            .to_string();

        let mut best_id: Option<String> = None;
        for term in &candidate_terms {
            let toks: Vec<&str> = term
                .split_whitespace()
                .filter(|t| t.len() >= 4 && t.is_ascii())
                .collect();
            if toks.len() >= 2 {
                if let Some((id, _)) = name_index
                    .iter()
                    .find(|(_, nm)| toks.iter().all(|t| nm.contains(t)))
                {
                    best_id = Some(id.clone());
                    break;
                }
            }
        }
        if best_id.is_none() && first_tok.len() >= 5 {
            let ascii_stem: String = first_tok
                .chars()
                .map(|c| match c {
                    'ā' => 'a',
                    'ī' => 'i',
                    'ū' => 'u',
                    'ṛ' => 'r',
                    'ś' | 'ṣ' => 's',
                    'ṇ' | 'ñ' | 'ṅ' => 'n',
                    'ṭ' => 't',
                    'ḍ' => 'd',
                    'ḥ' | 'ṃ' => ' ',
                    other => other,
                })
                .collect();
            let stem = ascii_stem.trim();
            if stem.len() >= 5 {
                let hits: Vec<&String> = name_index
                    .iter()
                    .filter(|(_, nm)| nm.split_whitespace().any(|w| w == stem))
                    .map(|(id, _)| id)
                    .collect();
                if hits.len() == 1 {
                    best_id = Some(hits[0].clone());
                }
            }
        }

        if let Some(gid) = best_id {
            if let Some(gp) = gen.people.get(&gid) {
                let rel_path = entry
                    .path()
                    .strip_prefix(janah_dir)
                    .unwrap_or(entry.path())
                    .display()
                    .to_string();
                let resolve_list = |ids: &[String]| -> Vec<String> {
                    ids.iter()
                        .filter_map(|id| gen.people.get(id).map(|x| format!("{} [{}]", x.name, id)))
                        .collect()
                };
                matches.push(JanahGeniMatch {
                    file: rel_path,
                    title,
                    family_unit,
                    geni_id: gid,
                    geni_name: gp.name.clone(),
                    rel_to_root: gp.rel_to_root.clone(),
                    parents: resolve_list(&gp.parents),
                    spouses: resolve_list(&gp.spouses),
                    children: resolve_list(&gp.children),
                });
            }
        }
    }
    matches.sort_by(|a, b| a.file.cmp(&b.file));
    Ok(matches)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_hovercard_family_edges() {
        let html = r#"
        Son of <a href="/people/Vasuki-Kadaba/6000000001407845055" data-profile-id="6000000001407845055">Vasuki Kadaba</a>
        and <a href="/people/Nagarathna-Vasuki/6000000001408151455" data-profile-id="6000000001408151455">Nagarathna Vasuki</a><br/>
        Husband of <a href="/people/Shruthi-Viswanath/6000000008176366845" data-profile-id="6000000008176366845">Shruthi Viswanath</a><br/>
        Father of <a href="/people/Supratyaya/6000000076799358608" data-profile-id="6000000076799358608">Supratyaya</a><br/>
        Brother of <a href="/people/Vidya/6000000001408151485" data-profile-id="6000000001408151485">Vidya Vasuki</a><br/>
        "#;
        let parsed = parse_hovercard_family(html);
        assert_eq!(parsed.parents, vec!["6000000001407845055", "6000000001408151455"]);
        assert_eq!(parsed.spouses, vec!["6000000008176366845"]);
        assert_eq!(parsed.children, vec!["6000000076799358608"]);
        assert_eq!(parsed.siblings, vec!["6000000001408151485"]);
        assert_eq!(parsed.names.get("6000000008176366845").map(String::as_str), Some("Shruthi Viswanath"));
    }

    #[test]
    fn test_parse_descriptor_birth_and_death() {
        let desc = "Birth: February 19, 1982 Bengaluru, India<br/> Death: January 1, 2099 Mysuru<br/> Managed by: <a href=\"/people/x\">Unknown</a>";
        let (b, by, d, dy) = parse_descriptor(desc);
        assert_eq!(b.as_deref(), Some("February 19, 1982 Bengaluru, India"));
        assert_eq!(by.as_deref(), Some("1982"));
        assert_eq!(d.as_deref(), Some("January 1, 2099 Mysuru"));
        assert_eq!(dy.as_deref(), Some("2099"));
    }

    #[test]
    fn test_shortest_kinship_path_and_capped_hops() {
        let mut people = BTreeMap::new();
        people.insert(
            "1".into(),
            GeniPerson {
                id: "1".into(),
                name: "Vishvas".into(),
                gender: Some("m".into()),
                siblings: vec!["2".into()],
                ..Default::default()
            },
        );
        people.insert(
            "2".into(),
            GeniPerson {
                id: "2".into(),
                name: "Vidya".into(),
                gender: Some("f".into()),
                siblings: vec!["1".into()],
                spouses: vec!["3".into()],
                ..Default::default()
            },
        );
        people.insert(
            "3".into(),
            GeniPerson {
                id: "3".into(),
                name: "Ravi Mallikarjuniah".into(),
                gender: Some("m".into()),
                spouses: vec!["2".into()],
                parents: vec!["4".into()],
                ..Default::default()
            },
        );
        people.insert(
            "4".into(),
            GeniPerson {
                id: "4".into(),
                name: "Mallikarjunaiah".into(),
                gender: Some("m".into()),
                children: vec!["3".into()],
                parents: vec!["5".into()],
                ..Default::default()
            },
        );
        people.insert(
            "5".into(),
            GeniPerson {
                id: "5".into(),
                name: "GreatParent".into(),
                gender: Some("m".into()),
                children: vec!["4".into()],
                ..Default::default()
            },
        );
        let mut gen = GeniGenealogy {
            root_id: "1".into(),
            spouse_root_id: None,
            scraped_at: "2026-12-27".into(),
            total_people: people.len(),
            people,
            unions: vec![],
        };
        let path = shortest_kinship_path(&gen, "1", "4").unwrap();
        assert_eq!(path.len(), 4);
        assert_eq!(path[1].1, "sister");
        assert_eq!(path[2].1, "husband");
        assert_eq!(path[3].1, "father");

        let mut capped = HashSet::new();
        capped.insert("3".to_string());
        apply_capped_branch_tags(&mut gen, &capped, &[], 2);
        assert_eq!(gen.people["1"].capped_branch_hop, None);
        assert_eq!(gen.people["2"].capped_branch_hop, None);
        assert_eq!(gen.people["3"].capped_branch_hop, Some(0));
        assert_eq!(gen.people["4"].capped_branch_hop, Some(1));
        assert_eq!(gen.people["5"].capped_branch_hop, Some(2));
    }

    #[test]
    fn test_save_and_load_toml_gz_roundtrip() {
        let mut people = BTreeMap::new();
        people.insert(
            "6000000001408151471".into(),
            GeniPerson {
                id: "6000000001408151471".into(),
                name: "Vishvas Iyengar Vasuki".into(),
                url: "https://www.geni.com/people/Vishvas-Vasuki/6000000001408151471".into(),
                gender: Some("m".into()),
                birth: Some("February 19, 1982 Bengaluru, India".into()),
                birth_year: Some("1982".into()),
                parents: vec!["10".into(), "20".into()],
                ..Default::default()
            },
        );
        let gen = GeniGenealogy {
            root_id: "6000000001408151471".into(),
            spouse_root_id: Some("6000000008176366845".into()),
            scraped_at: "2026-12-27T00:00:00Z".into(),
            total_people: 1,
            people,
            unions: vec![GeniUnion {
                union_id: "u1".into(),
                status: Some("c".into()),
                partners: vec!["10".into(), "20".into()],
                children: vec!["6000000001408151471".into()],
            }],
        };
        let dir = tempfile::tempdir().unwrap();
        let toml_gz = dir.path().join("tree.toml.gz");
        save_genealogy(&gen, &toml_gz).unwrap();
        let loaded = load_genealogy(&toml_gz).unwrap();
        assert_eq!(loaded.total_people, 1);
        assert_eq!(loaded.people["6000000001408151471"].name, "Vishvas Iyengar Vasuki");
        assert_eq!(loaded.unions.len(), 1);
    }

    #[test]
    fn test_widow_and_half_sibling_and_unlinked_detection() {
        let html = r#"
        Widow of <a href="/people/Spouse/111111" data-profile-id="111111">Spouse Name</a><br/>
        Half-brother of <a href="/people/Half/222222" data-profile-id="222222">Half Name</a><br/>
        "#;
        let parsed = parse_hovercard_family(html);
        assert_eq!(parsed.spouses, vec!["111111"]);
        assert_eq!(parsed.siblings, vec!["222222"]);
        assert!(!hovercard_has_unlinked_text(html));
        assert!(hovercard_has_unlinked_text(
            "Mother of <a href='/people/A/111111'>A</a> and Janaki Krishnamurthy<br/>"
        ));
    }

    #[test]
    fn test_merge_fetch_tree_avoids_nid_collisions() {
        let mut cache = serde_json::json!({});
        // First fetch_tree uses n=10 for Ramaa, n=11 for Janaki
        let ft1 = serde_json::json!({
            "tree": {
                "nodes": [
                    {"n": 10, "pr_id": "100", "nm": "BK Ramaa", "g": "f"},
                    {"n": 11, "pr_id": "200", "nm": "Janaki Krishnamurthy", "g": "f"}
                ],
                "unions": [
                    {"u": 1, "t": "c", "m": "m1", "p": [10], "c": [11]}
                ]
            }
        });
        // Second fetch_tree reuses n=10 for Janaki and n=11 for Kiran!
        let ft2 = serde_json::json!({
            "tree": {
                "nodes": [
                    {"n": 10, "pr_id": "200", "nm": "Janaki Krishnamurthy", "g": "f"},
                    {"n": 11, "pr_id": "300", "nm": "Kiran Sampat", "g": "m"}
                ],
                "unions": [
                    {"u": 1, "t": "c", "m": "m2", "p": [10], "c": [11]}
                ]
            }
        });
        merge_fetch_tree_into_cache(&mut cache, &ft1, None);
        merge_fetch_tree_into_cache(&mut cache, &ft2, None);
        let gen = build_genealogy_from_cache_value(&cache, "100", None);
        assert_eq!(gen.people["100"].children, vec!["200"]);
        assert_eq!(gen.people["200"].parents, vec!["100"]);
        assert_eq!(gen.people["200"].children, vec!["300"]);
        assert_eq!(gen.people["300"].parents, vec!["200"]);
    }

    #[test]
    fn test_minus_one_unions_do_not_merge() {
        let mut cache = serde_json::json!({});
        let ft1 = serde_json::json!({
            "tree": {
                "nodes": [
                    {"n": 1, "pr_id": "101", "nm": "Sib A1"},
                    {"n": 2, "pr_id": "102", "nm": "Sib A2"}
                ],
                "unions": [{"u": 9, "m": "-1", "p": [], "c": [1, 2]}]
            }
        });
        let ft2 = serde_json::json!({
            "tree": {
                "nodes": [
                    {"n": 1, "pr_id": "201", "nm": "Sib B1"},
                    {"n": 2, "pr_id": "202", "nm": "Sib B2"}
                ],
                "unions": [{"u": 9, "m": "-1", "p": [], "c": [1, 2]}]
            }
        });
        merge_fetch_tree_into_cache(&mut cache, &ft1, None);
        merge_fetch_tree_into_cache(&mut cache, &ft2, None);
        let gen = build_genealogy_from_cache_value(&cache, "101", None);
        assert_eq!(gen.people["101"].siblings, vec!["102"]);
        assert_eq!(gen.people["201"].siblings, vec!["202"]);
        assert_eq!(gen.unions.len(), 2);
    }
}
