//! Pure path-mapping and command-planning logic for Vedic svara dict rebuilds.
//! Port of the pure parts of `doc_curation.sanskrit.accent.rebuild_dicts`.
//! Subprocess/git/cache orchestration stays in Python.

use regex::Regex;
use std::collections::BTreeSet;
use std::sync::OnceLock;

pub const CANONICAL_ORDER: &[&str] = &[
    "ts", "tb", "tk", "ms", "ks", "rv", "av", "vs-m", "vs-k", "sb-m", "sb-k",
];

fn alias(key: &str) -> String {
    let lower = key.trim().to_lowercase();
    match lower.as_str() {
        "sb" | "sbm" => "sb-m".to_string(),
        "sbk" => "sb-k".to_string(),
        "vsm" => "vs-m".to_string(),
        "vsk" => "vs-k".to_string(),
        "ts" => "ts".to_string(),
        "tb" => "tb".to_string(),
        "tk" => "tk".to_string(),
        "ms" => "ms".to_string(),
        "ks" => "ks".to_string(),
        "rv" => "rv".to_string(),
        "av" => "av".to_string(),
        "vs-m" => "vs-m".to_string(),
        "vs-k" => "vs-k".to_string(),
        "sb-m" => "sb-m".to_string(),
        "sb-k" => "sb-k".to_string(),
        _ => lower,
    }
}

pub fn normalize_corpus_key(key: &str) -> Result<String, String> {
    let norm = alias(key);
    if CANONICAL_ORDER.contains(&norm.as_str()) {
        Ok(norm)
    } else {
        Err(format!(
            "Unknown Vedic corpus key {:?}; expected one of: {}",
            key,
            CANONICAL_ORDER.join(", ")
        ))
    }
}

struct PathRule {
    pat: Regex,
    corpus: Option<&'static str>,
}

fn path_rules() -> &'static Vec<PathRule> {
    static V: OnceLock<Vec<PathRule>> = OnceLock::new();
    V.get_or_init(|| {
        vec![
            PathRule { pat: Regex::new(r"/taittirIyam/.*/AraNyakam/").unwrap(), corpus: None },
            PathRule { pat: Regex::new(r"/taittirIyam/.*/ekAgnikANDam/").unwrap(), corpus: None },
            PathRule { pat: Regex::new(r"/taittirIyam/sUtram/").unwrap(), corpus: None },
            PathRule { pat: Regex::new(r"/atharva/paippalAdam/").unwrap(), corpus: None },
            PathRule { pat: Regex::new(r"/taittirIyam/(?:sArasvata-vibhAgaH/)?saMhitA/").unwrap(), corpus: Some("ts") },
            PathRule { pat: Regex::new(r"/taittirIyam/(?:sArasvata-vibhAgaH/)?brAhmaNam/").unwrap(), corpus: Some("tb") },
            PathRule { pat: Regex::new(r"/taittirIyam/(?:sArasvata-vibhAgaH/)?kAThakam/").unwrap(), corpus: Some("tk") },
            PathRule { pat: Regex::new(r"/kAThakam/").unwrap(), corpus: Some("ks") },
            PathRule { pat: Regex::new(r"/maitrAyaNIyam/").unwrap(), corpus: Some("ms") },
            PathRule { pat: Regex::new(r"/vAjasaneyam/mAdhyandinam/saMhitA/").unwrap(), corpus: Some("vs-m") },
            PathRule { pat: Regex::new(r"/vAjasaneyam/kANvam/saMhitA/").unwrap(), corpus: Some("vs-k") },
            PathRule { pat: Regex::new(r"/vAjasaneyam/mAdhyandinam/shatapatha-brAhmaNam/").unwrap(), corpus: Some("sb-m") },
            PathRule { pat: Regex::new(r"/vAjasaneyam/kANvam/shatapatha-brAhmaNam/").unwrap(), corpus: Some("sb-k") },
            PathRule { pat: Regex::new(r"/vedAH_Rk/(?:static|content)/shAkalam/").unwrap(), corpus: Some("rv") },
            PathRule { pat: Regex::new(r"/vedAH/(?:static|content)/atharva/shaunakam/").unwrap(), corpus: Some("av") },
        ]
    })
}

/// Map a file path (slash-normalized) to the native corpus key, if any.
/// Returns Some(None) meaning "matched a rule that explicitly yields no corpus" (TA/EK/Paippalada)
/// vs None meaning "no rule matched".
pub fn detect_native_corpus_for_path(norm_path: &str) -> Option<Option<String>> {
    for rule in path_rules() {
        if rule.pat.is_match(norm_path) {
            return Some(rule.corpus.map(|s| s.to_string()));
        }
    }
    None
}

fn embedded_header_rules() -> &'static Vec<(&'static str, &'static str)> {
    static V: OnceLock<Vec<(&'static str, &'static str)>> = OnceLock::new();
    V.get_or_init(|| vec![
        ("काठकम्", "ks"),
        ("मैत्रायणीयम्", "ms"),
        ("तैत्तिरीय-ब्राह्मणम्", "tb"),
        ("तैत्तिरीयब्राह्मणम्", "tb"),
        ("तैत्तिरीय-काठकम्", "tk"),
        ("तैत्तिरीय-संहिता", "ts"),
        ("माध्यन्दिन-ब्राह्मणम्", "sb-m"),
        ("शतपथ-ब्राह्मणम्", "sb-m"),
        ("काण्व-ब्राह्मणम्", "sb-k"),
        ("वाजसनेय-माध्यन्दिन", "vs-m"),
        ("वाजसनेय-काण्व", "vs-k"),
    ])
}

/// Given a padapatha summary header inner text (the (...) part), return corpus keys it implies.
pub fn corpora_from_padapatha_header(header: &str) -> Vec<String> {
    if header.contains("तैत्तिरीयारण्यकम्") || header.contains("एकाग्निकाण्डम्") || header.contains("पैप्पलादम्") {
        return vec![];
    }
    let mut out: Vec<String> = Vec::new();
    for (token, ckey) in embedded_header_rules() {
        if header.contains(token) {
            let s = ckey.to_string();
            if !out.contains(&s) { out.push(s); }
        }
    }
    out
}

fn padapatha_summary_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"<summary>\s*पद-पाठः\s*\(([^)]+)\)\s*</summary>").unwrap())
}

/// Extract embedded padapatha headers from markdown text (lightweight scan).
/// Skips content inside `<div class="js_include"` ... `</div>` blocks to mirror
/// Python's `skip_js_includes=True` behavior (best-effort).
pub fn extract_embedded_padapatha_headers(text: &str) -> Vec<String> {
    // Remove js_include div blocks (simple nesting not fully handled, but good enough for this case).
    // We remove from <div class="js_include" to matching </div> at same rough level by a simple state machine.
    let mut filtered = String::with_capacity(text.len());
    let mut i = 0;
    let bytes = text.as_bytes();
    let lower = text.to_lowercase();
    while i < text.len() {
        if lower[i..].starts_with("<div") && lower[i..].contains("js_include") {
            // check if this opening div is a js_include
            // find end of this tag
            if let Some(gt_rel) = text[i..].find('>') {
                let tag = &text[i..i+gt_rel+1];
                if tag.contains("js_include") {
                    // skip until closing </div>
                    let mut depth = 1usize;
                    let mut j = i + gt_rel + 1;
                    while j < text.len() && depth > 0 {
                        let rest_lower = &lower[j..];
                        if rest_lower.starts_with("<div") {
                            depth += 1;
                            if let Some(g) = text[j..].find('>') { j += g + 1; } else { j = text.len(); }
                        } else if rest_lower.starts_with("</div>") {
                            depth -= 1;
                            j += 6;
                        } else {
                            // advance by one char
                            let ch = text[j..].chars().next().unwrap();
                            j += ch.len_utf8();
                        }
                    }
                    i = j;
                    continue;
                }
            }
        }
        let ch = text[i..].chars().next().unwrap();
        filtered.push(ch);
        i += ch.len_utf8();
        let _ = bytes; // silence
    }

    let mut headers = Vec::new();
    for caps in padapatha_summary_re().captures_iter(&filtered) {
        headers.push(caps.get(1).unwrap().as_str().to_string());
    }
    headers
}

/// Detect corpora for a single path. `file_text` is Some when the .md file exists and should be inspected.
pub fn detect_corpora_for_path(norm_path: &str, file_text: Option<&str>) -> Vec<String> {
    let mut found: BTreeSet<String> = BTreeSet::new();
    if let Some(native) = detect_native_corpus_for_path(norm_path) {
        if let Some(c) = native { found.insert(c); }
        // if native was Some(None) (TA/EK/Paippalada) we add nothing from path
    }
    if norm_path.ends_with(".md") {
        if let Some(text) = file_text {
            if text.contains("पद-पाठः") {
                for hdr in extract_embedded_padapatha_headers(text) {
                    for c in corpora_from_padapatha_header(&hdr) {
                        found.insert(c);
                    }
                }
            }
        }
    }
    // return in canonical order
    CANONICAL_ORDER.iter().filter(|k| found.contains(**k)).map(|s| s.to_string()).collect()
}

pub fn detect_corpora_for_paths(paths_and_texts: &[(String, Option<String>)]) -> Vec<String> {
    let mut found: BTreeSet<String> = BTreeSet::new();
    for (p, t) in paths_and_texts {
        for c in detect_corpora_for_path(p, t.as_deref()) {
            found.insert(c);
        }
    }
    CANONICAL_ORDER.iter().filter(|k| found.contains(**k)).map(|s| s.to_string()).collect()
}

#[derive(Clone, Debug)]
pub struct CorpusSpec {
    pub key: String,
    pub padasvara_module: String,
    pub padasvara_args: Vec<String>,
    pub prakrti_key: String,
    pub dict_names: Vec<String>,
    pub updates_unified_lexicon: bool,
}

pub fn corpus_spec(key: &str) -> Option<CorpusSpec> {
    let s = |k:&str,m:&str,a:&[&str],pk:&str,d:&[&str],u:bool| CorpusSpec {
        key:k.to_string(), padasvara_module:m.to_string(),
        padasvara_args:a.iter().map(|x|x.to_string()).collect(),
        prakrti_key:pk.to_string(), dict_names:d.iter().map(|x|x.to_string()).collect(),
        updates_unified_lexicon:u,
    };
    Some(match key {
        "ts" => s("ts","dict_curation_projects.conversion.babylon.dict_specific.veda.taittiriya",&[],"ts",&["kyv-ts-padasvara","kyv-ts-prakRti-svara"],true),
        "tb" => s("tb","dict_curation_projects.conversion.babylon.dict_specific.veda.taittiriya_brahmana",&["--corpus","tb"],"tb",&["kyv-tb-pada-svara","kyv-tb-prakRti-svara"],false),
        "tk" => s("tk","dict_curation_projects.conversion.babylon.dict_specific.veda.taittiriya_brahmana",&["--corpus","tk"],"tk",&["kyv-tk-pada-svara","kyv-tk-prakRti-svara"],false),
        "ms" => s("ms","dict_curation_projects.conversion.babylon.dict_specific.veda.krishna_yajur_ks_ms",&["--corpus","ms"],"ms",&["kyv-ms-pada-svara","kyv-ms-prakRti-svara"],false),
        "ks" => s("ks","dict_curation_projects.conversion.babylon.dict_specific.veda.krishna_yajur_ks_ms",&["--corpus","ks"],"ks",&["kyv-ks-pada-svara","kyv-ks-prakRti-svara"],false),
        "rv" => s("rv","dict_curation_projects.conversion.babylon.dict_specific.veda.rgveda",&[],"rv",&["rv-padasvara-dev","rv-prakRti-svara-dev"],true),
        "av" => s("av","dict_curation_projects.conversion.babylon.dict_specific.veda.atharva",&[],"av",&["av-padasvara","av-prakRti-svara"],true),
        "vs-m" => s("vs-m","dict_curation_projects.conversion.babylon.dict_specific.veda.madhyandina",&["--recension","madhyandina"],"vs-m",&["syv-vs-m-padasvara","syv-vs-m-prakRti-svara"],true),
        "vs-k" => s("vs-k","dict_curation_projects.conversion.babylon.dict_specific.veda.madhyandina",&["--recension","kanva"],"vs-k",&["syv-vs-k-padasvara","syv-vs-k-prakRti-svara"],true),
        "sb-m" => s("sb-m","dict_curation_projects.conversion.babylon.dict_specific.veda.shatapatha",&["--recension","madhyandina"],"sb",&["syv-sb-m-pada-svara","syv-sb-m-prakRti-svara"],true),
        "sb-k" => s("sb-k","dict_curation_projects.conversion.babylon.dict_specific.veda.shatapatha",&["--recension","kanva"],"sb-k",&["syv-sb-k-pada-svara","syv-sb-k-prakRti-svara"],true),
        _ => return None,
    })
}

struct CombinedPair {
    k1: &'static str,
    k2: &'static str,
    module: &'static str,
    args: &'static [&'static str],
}

fn combined_pairs() -> &'static [CombinedPair] {
    static V: OnceLock<Vec<CombinedPair>> = OnceLock::new();
    V.get_or_init(|| vec![
        CombinedPair { k1:"tb", k2:"tk", module:"dict_curation_projects.conversion.babylon.dict_specific.veda.taittiriya_brahmana", args:&["--corpus","all"] },
        CombinedPair { k1:"ms", k2:"ks", module:"dict_curation_projects.conversion.babylon.dict_specific.veda.krishna_yajur_ks_ms", args:&["--corpus","all"] },
        CombinedPair { k1:"vs-m", k2:"vs-k", module:"dict_curation_projects.conversion.babylon.dict_specific.veda.madhyandina", args:&["--recension","all"] },
        CombinedPair { k1:"sb-m", k2:"sb-k", module:"dict_curation_projects.conversion.babylon.dict_specific.veda.shatapatha", args:&["--recension","all"] },
    ]).as_slice()
}

pub fn build_rebuild_commands(corpora: &[String], python_exe: &str) -> Result<Vec<Vec<String>>, String> {
    let mut ordered: Vec<String> = Vec::new();
    let mut selected: BTreeSet<String> = BTreeSet::new();
    for c in corpora {
        selected.insert(normalize_corpus_key(c)?);
    }
    for k in CANONICAL_ORDER {
        if selected.contains(*k) { ordered.push((*k).to_string()); }
    }
    if ordered.is_empty() { return Ok(vec![]); }
    let mut cmds: Vec<Vec<String>> = Vec::new();
    let mut covered: BTreeSet<String> = BTreeSet::new();
    for pair in combined_pairs() {
        if selected.contains(pair.k1) && selected.contains(pair.k2) {
            let mut cmd = vec![python_exe.to_string(), "-m".to_string(), pair.module.to_string()];
            cmd.extend(pair.args.iter().map(|s| s.to_string()));
            cmds.push(cmd);
            covered.insert(pair.k1.to_string());
            covered.insert(pair.k2.to_string());
        }
    }
    for key in &ordered {
        if covered.contains(key) { continue; }
        let spec = corpus_spec(key).ok_or_else(|| format!("unknown corpus {}", key))?;
        let mut cmd = vec![python_exe.to_string(), "-m".to_string(), spec.padasvara_module];
        cmd.extend(spec.padasvara_args);
        cmds.push(cmd);
    }
    let mut prakrti_keys: Vec<String> = Vec::new();
    for key in &ordered {
        let spec = corpus_spec(key).ok_or_else(|| format!("unknown corpus {}", key))?;
        if !prakrti_keys.contains(&spec.prakrti_key) { prakrti_keys.push(spec.prakrti_key); }
    }
    let mut cmd = vec![python_exe.to_string(), "-m".to_string(), "dict_curation_projects.conversion.babylon.dict_specific.veda.prakrti_svara".to_string()];
    cmd.extend(prakrti_keys);
    cmds.push(cmd);
    Ok(cmds)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize() {
        assert_eq!(normalize_corpus_key("sb").unwrap(), "sb-m");
        assert_eq!(normalize_corpus_key("sb-k").unwrap(), "sb-k");
        assert!(normalize_corpus_key("nope").is_err());
    }

    #[test]
    fn test_detect_native_path() {
        assert_eq!(detect_native_corpus_for_path("/x/taittirIyam/sArasvata-vibhAgaH/saMhitA/a.md"), Some(Some("ts".to_string())));
        assert_eq!(detect_native_corpus_for_path("/x/taittirIyam/sArasvata-vibhAgaH/AraNyakam/a.md"), Some(None));
        assert_eq!(detect_native_corpus_for_path("/x/atharva/paippalAdam/a.md"), Some(None));
    }

    #[test]
    fn test_embedded_headers() {
        let text = "<details><summary>पद-पाठः (यान्त्रिकः - काठकम् - 0/10 व्यत्यस्त-स्वराः)</summary>\n- आ᳓\n</details>\n<details><summary>पद-पाठः (यान्त्रिकः - मैत्रायणीयम्)</summary>\n- आ᳓\n</details>\n";
        let hs = extract_embedded_padapatha_headers(text);
        assert_eq!(hs.len(), 2);
        let mut found = BTreeSet::new();
        for h in hs { for c in corpora_from_padapatha_header(&h) { found.insert(c); } }
        assert!(found.contains("ks"));
        assert!(found.contains("ms"));
    }

    #[test]
    fn test_build_commands() {
        let cmds = build_rebuild_commands(&["ks".to_string(),"ms".to_string(),"sb".to_string(),"sb-k".to_string(),"tb".to_string()], "/venv/bin/python").unwrap();
        assert_eq!(cmds.len(), 4);
        assert_eq!(cmds[0], vec!["/venv/bin/python","-m","dict_curation_projects.conversion.babylon.dict_specific.veda.krishna_yajur_ks_ms","--corpus","all"]);
        assert_eq!(cmds[1], vec!["/venv/bin/python","-m","dict_curation_projects.conversion.babylon.dict_specific.veda.shatapatha","--recension","all"]);
        assert_eq!(cmds[2], vec!["/venv/bin/python","-m","dict_curation_projects.conversion.babylon.dict_specific.veda.taittiriya_brahmana","--corpus","tb"]);
        assert_eq!(cmds[3], vec!["/venv/bin/python","-m","dict_curation_projects.conversion.babylon.dict_specific.veda.prakrti_svara","tb","ms","ks","sb","sb-k"]);
    }
}
