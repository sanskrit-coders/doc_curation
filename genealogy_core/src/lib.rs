//! Pure-Rust, WASM-compatible genealogy query engine:
//! - Fast TOML loader for `geni_tree.toml`
//! - Indic phonetic/fuzzy + regex person search (powered by `sanscript::phonetic`)
//! - `n` shortest kinship paths (+ all equally long ties), chordless or with detours
//! - Common blood ancestors within `N` generations (with MRCA detection & lineages)
//! - Ancestor/descendant lineage walks

use regex::RegexBuilder;
use sanscript::{
    consonant_skeleton, damerau_levenshtein_max, fold_latin_diacritics, normalize_indic_token,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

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

// ---- Fast zero-dependency TOML parser for GeniGenealogy ----

fn unescape_basic_toml(s: &str) -> String {
    if !s.contains('\\') {
        return s.to_string();
    }
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\\' && i + 1 < bytes.len() {
            i += 1;
            match bytes[i] {
                b'n' => out.push('\n'),
                b't' => out.push('\t'),
                b'r' => out.push('\r'),
                b'"' => out.push('"'),
                b'\\' => out.push('\\'),
                b'u' if i + 4 < bytes.len() => {
                    if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 5]) {
                        if let Ok(cp) = u32::from_str_radix(hex, 16) {
                            if let Some(ch) = char::from_u32(cp) {
                                out.push(ch);
                                i += 4;
                                i += 1;
                                continue;
                            }
                        }
                    }
                    out.push_str("\\u");
                }
                b'U' if i + 8 < bytes.len() => {
                    if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 9]) {
                        if let Ok(cp) = u32::from_str_radix(hex, 16) {
                            if let Some(ch) = char::from_u32(cp) {
                                out.push(ch);
                                i += 8;
                                i += 1;
                                continue;
                            }
                        }
                    }
                    out.push_str("\\U");
                }
                other => {
                    out.push(other as char);
                }
            }
            i += 1;
        } else {
            let ch = s[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

fn strip_toml_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_basic = false;
    let mut in_literal = false;
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if in_basic {
            if c == b'\\' {
                i += 2;
                continue;
            }
            if c == b'"' {
                in_basic = false;
            }
        } else if in_literal {
            if c == b'\'' {
                in_literal = false;
            }
        } else {
            match c {
                b'"' => in_basic = true,
                b'\'' => in_literal = true,
                b'#' => return &line[..i],
                _ => {}
            }
        }
        i += 1;
    }
    line
}

#[derive(Debug, Clone)]
enum TomlVal {
    Str(String),
    Int(i64),
    Bool(bool),
    Arr(Vec<String>),
}

fn parse_toml_string_array(inner: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut cur = String::new();
    let mut in_str: Option<u8> = None;
    let bytes = inner.as_bytes();
    let mut k = 0;
    while k < bytes.len() {
        let b = bytes[k];
        if in_str == Some(b'"') {
            if b == b'\\' && k + 1 < bytes.len() {
                cur.push('\\');
                let ch = inner[k + 1..].chars().next().unwrap();
                cur.push(ch);
                k += 1 + ch.len_utf8();
                continue;
            } else if b == b'"' {
                cur.push('"');
                in_str = None;
                k += 1;
                continue;
            }
        } else if in_str == Some(b'\'') {
            if b == b'\'' {
                cur.push('\'');
                in_str = None;
                k += 1;
                continue;
            }
        } else if b == b'"' || b == b'\'' {
            in_str = Some(b);
            cur.push(b as char);
            k += 1;
            continue;
        } else if b == b',' {
            let tok = cur.trim();
            if !tok.is_empty() {
                if let Some(s) = parse_simple_string(tok) {
                    items.push(s);
                }
            }
            cur.clear();
            k += 1;
            continue;
        }
        let ch = inner[k..].chars().next().unwrap();
        cur.push(ch);
        k += ch.len_utf8();
    }
    let last = cur.trim();
    if !last.is_empty() {
        if let Some(s) = parse_simple_string(last) {
            items.push(s);
        }
    }
    items
}

fn parse_simple_string(v: &str) -> Option<String> {
    let v = v.trim();
    if v.starts_with('"') && v.ends_with('"') && v.len() >= 2 {
        Some(unescape_basic_toml(&v[1..v.len() - 1]))
    } else if v.starts_with('\'') && v.ends_with('\'') && v.len() >= 2 {
        Some(v[1..v.len() - 1].to_string())
    } else {
        None
    }
}

fn parse_toml_value(raw: &str, lines: &[&str], idx: &mut usize) -> TomlVal {
    let v = raw.trim();
    if v == "true" {
        return TomlVal::Bool(true);
    }
    if v == "false" {
        return TomlVal::Bool(false);
    }
    if let Ok(n) = v.parse::<i64>() {
        return TomlVal::Int(n);
    }
    if let Some(rest0) = v.strip_prefix("\"\"\"") {
        let rest = rest0.strip_prefix('\n').unwrap_or(rest0);
        if let Some(ci) = rest.find("\"\"\"") {
            if !rest[..ci].ends_with('\\') {
                return TomlVal::Str(unescape_basic_toml(&rest[..ci]));
            }
        }
        let mut buf = vec![rest];
        while *idx + 1 < lines.len() {
            *idx += 1;
            let ln = lines[*idx];
            if let Some(ci) = ln.find("\"\"\"") {
                buf.push(&ln[..ci]);
                return TomlVal::Str(unescape_basic_toml(&buf.join("\n")));
            }
            buf.push(ln);
        }
        return TomlVal::Str(unescape_basic_toml(&buf.join("\n")));
    }
    if let Some(rest0) = v.strip_prefix("'''") {
        let rest = rest0.strip_prefix('\n').unwrap_or(rest0);
        if let Some(ci) = rest.find("'''") {
            return TomlVal::Str(rest[..ci].to_string());
        }
        let mut buf = vec![rest];
        while *idx + 1 < lines.len() {
            *idx += 1;
            let ln = lines[*idx];
            if let Some(ci) = ln.find("'''") {
                buf.push(&ln[..ci]);
                return TomlVal::Str(buf.join("\n"));
            }
            buf.push(ln);
        }
        return TomlVal::Str(buf.join("\n"));
    }
    if let Some(s) = parse_simple_string(v) {
        return TomlVal::Str(s);
    }
    if v.starts_with('[') {
        let mut combined = v.to_string();
        while !combined.trim_end().ends_with(']') && *idx + 1 < lines.len() {
            *idx += 1;
            combined.push('\n');
            combined.push_str(strip_toml_comment(lines[*idx]));
        }
        let trimmed = combined.trim();
        let inner = if trimmed.len() >= 2 && trimmed.starts_with('[') && trimmed.ends_with(']') {
            &trimmed[1..trimmed.len() - 1]
        } else {
            ""
        };
        return TomlVal::Arr(parse_toml_string_array(inner));
    }
    TomlVal::Str(v.to_string())
}

/// Parse a `geni_tree.toml` text string into a `GeniGenealogy`.
pub fn parse_genealogy_toml(text: &str) -> Result<GeniGenealogy, String> {
    let mut gen = GeniGenealogy::default();
    let lines: Vec<&str> = text.lines().collect();

    enum Section {
        Root,
        Person(String),
        Union(usize),
        Other,
    }
    let mut section = Section::Root;

    let mut idx = 0usize;
    while idx < lines.len() {
        let raw_line = lines[idx].trim_end_matches('\r');
        let line = strip_toml_comment(raw_line).trim();
        if line.is_empty() {
            idx += 1;
            continue;
        }
        if line == "[[unions]]" {
            let u_idx = gen.unions.len();
            gen.unions.push(GeniUnion::default());
            section = Section::Union(u_idx);
            idx += 1;
            continue;
        }
        if let Some(inner) = line.strip_prefix("[people.").and_then(|s| s.strip_suffix(']')) {
            let mut pid = inner.trim().to_string();
            if let Some(unq) = parse_simple_string(&pid) {
                pid = unq;
            }
            gen.people.entry(pid.clone()).or_insert_with(|| GeniPerson {
                id: pid.clone(),
                ..Default::default()
            });
            section = Section::Person(pid);
            idx += 1;
            continue;
        }
        if line.starts_with('[') {
            section = Section::Other;
            idx += 1;
            continue;
        }
        let Some(eq) = line.find('=') else {
            idx += 1;
            continue;
        };
        let key = line[..eq].trim();
        let val_raw = &line[eq + 1..];
        let val = parse_toml_value(val_raw, &lines, &mut idx);

        match &section {
            Section::Root => match (key, val) {
                ("root_id", TomlVal::Str(s)) => gen.root_id = s,
                ("spouse_root_id", TomlVal::Str(s)) => gen.spouse_root_id = Some(s),
                ("scraped_at", TomlVal::Str(s)) => gen.scraped_at = s,
                ("total_people", TomlVal::Int(n)) if n >= 0 => gen.total_people = n as usize,
                _ => {}
            },
            Section::Person(pid) => {
                if let Some(p) = gen.people.get_mut(pid) {
                    match (key, val) {
                        ("id", TomlVal::Str(s)) => p.id = s,
                        ("name", TomlVal::Str(s)) => p.name = s,
                        ("url", TomlVal::Str(s)) => p.url = s,
                        ("first_name", TomlVal::Str(s)) => p.first_name = Some(s),
                        ("middle_name", TomlVal::Str(s)) => p.middle_name = Some(s),
                        ("last_name", TomlVal::Str(s)) => p.last_name = Some(s),
                        ("gender", TomlVal::Str(s)) => p.gender = Some(s),
                        ("deceased", TomlVal::Bool(b)) => p.deceased = b,
                        ("birth", TomlVal::Str(s)) => p.birth = Some(s),
                        ("birth_year", TomlVal::Str(s)) => p.birth_year = Some(s),
                        ("death", TomlVal::Str(s)) => p.death = Some(s),
                        ("death_year", TomlVal::Str(s)) => p.death_year = Some(s),
                        ("location", TomlVal::Str(s)) => p.location = Some(s),
                        ("rel_to_root", TomlVal::Str(s)) => p.rel_to_root = Some(s),
                        ("rel_to_spouse", TomlVal::Str(s)) => p.rel_to_spouse = Some(s),
                        ("immediate_family_text", TomlVal::Str(s)) => {
                            p.immediate_family_text = Some(s)
                        }
                        ("parents", TomlVal::Arr(a)) => p.parents = a,
                        ("spouses", TomlVal::Arr(a)) => p.spouses = a,
                        ("children", TomlVal::Arr(a)) => p.children = a,
                        ("siblings", TomlVal::Arr(a)) => p.siblings = a,
                        ("managed_by", TomlVal::Str(s)) => p.managed_by = Some(s),
                        ("privacy", TomlVal::Str(s)) => p.privacy = Some(s),
                        ("capped_branch_hop", TomlVal::Int(n)) if n >= 0 => {
                            p.capped_branch_hop = Some(n as usize)
                        }
                        _ => {}
                    }
                }
            }
            Section::Union(u_idx) => {
                if let Some(u) = gen.unions.get_mut(*u_idx) {
                    match (key, val) {
                        ("union_id", TomlVal::Str(s)) => u.union_id = s,
                        ("status", TomlVal::Str(s)) => u.status = Some(s),
                        ("partners", TomlVal::Arr(a)) => u.partners = a,
                        ("children", TomlVal::Arr(a)) => u.children = a,
                        _ => {}
                    }
                }
            }
            Section::Other => {}
        }
        idx += 1;
    }

    if gen.total_people == 0 {
        gen.total_people = gen.people.len();
    }
    Ok(gen)
}

// ---- Phonetic / fuzzy / regex search ----

#[derive(Debug, Clone, Copy)]
pub struct SearchOptions {
    pub fuzzy: bool,
    pub regex: bool,
}

impl Default for SearchOptions {
    fn default() -> Self {
        Self {
            fuzzy: true,
            regex: false,
        }
    }
}

pub struct SearchEntry {
    pub id: String,
    pub name_folded: String,
    pub hay_folded: String,
    pub name_norms: Vec<String>,
    pub name_skels: Vec<String>,
    pub other_norms: Vec<String>,
    pub rel_len: usize,
}

pub struct SearchIndex {
    pub entries: Vec<SearchEntry>,
}

fn split_search_tokens(s: &str) -> Vec<&str> {
    s.split(|c: char| !c.is_alphanumeric() && !(0x0900..=0x0D7F).contains(&(c as u32)))
        .filter(|t| !t.is_empty())
        .collect()
}

fn fold_search_text(s: &str) -> String {
    if s.chars().any(|c| (0x0900..=0x0D7F).contains(&(c as u32))) {
        return String::new();
    }
    fold_latin_diacritics(s).to_ascii_lowercase()
}

impl SearchIndex {
    pub fn build(gen: &GeniGenealogy) -> Self {
        let mut norm_cache: HashMap<String, String> = HashMap::new();
        let mut get_norm = |raw: &str| -> String {
            if let Some(v) = norm_cache.get(raw) {
                return v.clone();
            }
            let v = normalize_indic_token(raw);
            norm_cache.insert(raw.to_string(), v.clone());
            v
        };

        let mut entries = Vec::with_capacity(gen.people.len());
        for (pid, p) in &gen.people {
            let name_folded = fold_search_text(&p.name);
            let mut hay_folded = String::with_capacity(name_folded.len() + 64);
            hay_folded.push_str(&name_folded);
            for part in [
                Some(p.id.as_str()),
                p.location.as_deref(),
                p.rel_to_root.as_deref(),
                p.rel_to_spouse.as_deref(),
                p.birth.as_deref(),
                p.death.as_deref(),
            ]
            .into_iter()
            .flatten()
            {
                if !part.is_empty() {
                    hay_folded.push(' ');
                    hay_folded.push_str(&fold_search_text(part));
                }
            }

            let mut name_norms = Vec::new();
            let mut name_skels = Vec::new();
            for tok in split_search_tokens(&p.name) {
                let nt = get_norm(tok);
                if !nt.is_empty() {
                    name_skels.push(consonant_skeleton(&nt));
                    name_norms.push(nt);
                }
            }

            let mut other_norms = Vec::new();
            for part in [
                p.location.as_deref(),
                p.rel_to_root.as_deref(),
                p.rel_to_spouse.as_deref(),
            ]
            .into_iter()
            .flatten()
            {
                for tok in split_search_tokens(part) {
                    let ot = get_norm(tok);
                    if !ot.is_empty() {
                        other_norms.push(ot);
                    }
                }
            }

            let rel_len = p
                .rel_to_root
                .as_deref()
                .or(p.rel_to_spouse.as_deref())
                .map(str::len)
                .unwrap_or(999);

            entries.push(SearchEntry {
                id: pid.clone(),
                name_folded,
                hay_folded,
                name_norms,
                name_skels,
                other_norms,
                rel_len,
            });
        }
        Self { entries }
    }
}

fn parse_regex_query(q: &str, force_regex: bool) -> Result<Option<regex::Regex>, String> {
    if q.starts_with('/') && q.len() >= 2 {
        if let Some(last_slash) = q[1..].rfind('/') {
            let pat = &q[1..1 + last_slash];
            let flags = &q[1 + last_slash + 1..];
            if !pat.is_empty()
                && flags
                    .chars()
                    .all(|c| matches!(c, 'd' | 'g' | 'i' | 'm' | 's' | 'u' | 'v' | 'y'))
            {
                let case_insensitive = if flags.is_empty() {
                    true
                } else {
                    flags.contains('i')
                };
                let mut builder = RegexBuilder::new(pat);
                builder
                    .case_insensitive(case_insensitive)
                    .multi_line(flags.contains('m'))
                    .dot_matches_new_line(flags.contains('s'));
                return builder
                    .build()
                    .map(Some)
                    .map_err(|e| format!("Invalid regular expression /{pat}/{flags}: {e}"));
            }
        }
    }
    if force_regex {
        return RegexBuilder::new(q)
            .case_insensitive(true)
            .build()
            .map(Some)
            .map_err(|e| format!("Invalid regular expression {q:?}: {e}"));
    }
    Ok(None)
}

/// Resolve a query using a prebuilt `SearchIndex` (supports Indic phonetic, skeleton, edit-distance, and `/regex/`).
pub fn find_people_indexed<'a>(
    gen: &'a GeniGenealogy,
    idx: &SearchIndex,
    query: &str,
    brahmana_only: bool,
    opts: SearchOptions,
) -> Result<Vec<&'a GeniPerson>, String> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    if let Some(exact) = gen.people.get(q) {
        if !brahmana_only || exact.capped_branch_hop.is_none() {
            return Ok(vec![exact]);
        }
        return Ok(Vec::new());
    }

    if let Some(re) = parse_regex_query(q, opts.regex)? {
        let mut hits: Vec<(&GeniPerson, usize, usize)> = Vec::new();
        for e in &idx.entries {
            let Some(p) = gen.people.get(&e.id) else {
                continue;
            };
            if brahmana_only && p.capped_branch_hop.is_some() {
                continue;
            }
            let name_hit = re.is_match(&p.name) || re.is_match(&e.name_folded);
            let other_hit = !name_hit
                && (re.is_match(&p.id)
                    || p.location.as_deref().is_some_and(|s| re.is_match(s))
                    || p.rel_to_root.as_deref().is_some_and(|s| re.is_match(s))
                    || p.rel_to_spouse.as_deref().is_some_and(|s| re.is_match(s))
                    || p.birth.as_deref().is_some_and(|s| re.is_match(s))
                    || p.death.as_deref().is_some_and(|s| re.is_match(s)));
            if name_hit || other_hit {
                hits.push((p, usize::from(!name_hit), e.rel_len));
            }
        }
        hits.sort_by(|a, b| {
            a.1.cmp(&b.1)
                .then(a.2.cmp(&b.2))
                .then_with(|| a.0.name.cmp(&b.0.name))
        });
        return Ok(hits.into_iter().map(|(p, _, _)| p).collect());
    }

    struct QSpec {
        folded: String,
        norm: String,
        skel: String,
        is_digits: bool,
        max_edit: usize,
        edit_cache: HashMap<String, bool>,
    }

    let mut q_specs: Vec<QSpec> = q
        .split_whitespace()
        .filter(|s| !s.is_empty())
        .map(|raw| {
            let folded = fold_search_text(raw);
            let norm = if opts.fuzzy {
                normalize_indic_token(raw)
            } else {
                String::new()
            };
            let skel = if opts.fuzzy && !norm.is_empty() {
                consonant_skeleton(&norm)
            } else {
                String::new()
            };
            let is_digits = !folded.is_empty() && folded.bytes().all(|b| b.is_ascii_digit());
            let max_edit = if !opts.fuzzy || is_digits {
                0
            } else if norm.len() >= 7 {
                2
            } else if norm.len() >= 4 {
                1
            } else {
                0
            };
            QSpec {
                folded,
                norm,
                skel,
                is_digits,
                max_edit,
                edit_cache: HashMap::new(),
            }
        })
        .collect();

    let mut scored: Vec<(&GeniPerson, u8, usize)> = Vec::new();
    for e in &idx.entries {
        let Some(p) = gen.people.get(&e.id) else {
            continue;
        };
        if brahmana_only && p.capped_branch_hop.is_some() {
            continue;
        }
        let mut worst_tier: u8 = 0;
        let mut matched_all = true;

        for sp in &mut q_specs {
            let mut tok_tier: u8 = 99;
            if !sp.folded.is_empty() && e.name_folded.contains(&sp.folded) {
                tok_tier = 0;
            } else if !sp.folded.is_empty() && e.hay_folded.contains(&sp.folded) {
                tok_tier = 1;
            } else if opts.fuzzy && !sp.is_digits && !sp.norm.is_empty() {
                if e.name_norms
                    .iter()
                    .any(|nt| nt == &sp.norm || nt.starts_with(&sp.norm))
                {
                    tok_tier = 2;
                } else if sp.norm.len() >= 3
                    && e.name_norms.iter().any(|nt| nt.contains(&sp.norm))
                {
                    tok_tier = 3;
                } else if e.other_norms.iter().any(|ot| {
                    ot == &sp.norm
                        || ot.starts_with(&sp.norm)
                        || (sp.norm.len() >= 3 && ot.contains(&sp.norm))
                }) {
                    tok_tier = 4;
                } else if sp.skel.len() >= 4 && e.name_skels.iter().any(|sk| sk == &sp.skel) {
                    tok_tier = 5;
                } else if sp.max_edit > 0
                    && e.name_norms.iter().any(|nt| {
                        if let Some(&cached) = sp.edit_cache.get(nt) {
                            return cached;
                        }
                        let ok = damerau_levenshtein_max(nt, &sp.norm, sp.max_edit) <= sp.max_edit;
                        sp.edit_cache.insert(nt.clone(), ok);
                        ok
                    })
                {
                    tok_tier = 6;
                }
            }
            if tok_tier == 99 {
                matched_all = false;
                break;
            }
            if tok_tier > worst_tier {
                worst_tier = tok_tier;
            }
        }

        if matched_all {
            scored.push((p, worst_tier, e.rel_len));
        }
    }

    scored.sort_by(|a, b| {
        a.1.cmp(&b.1)
            .then(a.2.cmp(&b.2))
            .then_with(|| a.0.name.cmp(&b.0.name))
    });
    Ok(scored.into_iter().map(|(p, _, _)| p).collect())
}

pub fn find_people_with_options<'a>(
    gen: &'a GeniGenealogy,
    query: &str,
    brahmana_only: bool,
    opts: SearchOptions,
) -> Result<Vec<&'a GeniPerson>, String> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    if let Some(exact) = gen.people.get(q) {
        if !brahmana_only || exact.capped_branch_hop.is_none() {
            return Ok(vec![exact]);
        }
        return Ok(Vec::new());
    }
    let idx = SearchIndex::build(gen);
    find_people_indexed(gen, &idx, q, brahmana_only, opts)
}

/// Resolve a query string (exact ID or Indic fuzzy/phonetic or `/regex/`) to matching people.
pub fn find_people<'a>(gen: &'a GeniGenealogy, query: &str) -> Vec<&'a GeniPerson> {
    find_people_with_options(gen, query, false, SearchOptions::default()).unwrap_or_default()
}

// ---- Graph / Kinship Paths ----

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PathStep {
    pub id: String,
    pub edge: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AnnotatedPathStep {
    pub id: String,
    pub edge: String,
    pub level: usize,
}

#[derive(Debug, Clone, Copy)]
pub struct PathOptions {
    pub chordless: bool,
    pub max_extra_hops: usize,
    pub max_visits: usize,
    pub max_paths_hard: usize,
}

impl Default for PathOptions {
    fn default() -> Self {
        Self {
            chordless: true,
            max_extra_hops: 10,
            max_visits: 200_000,
            max_paths_hard: 500,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KinshipPathsResult {
    pub paths: Vec<Vec<PathStep>>,
    pub min_hops: Option<usize>,
    pub truncated: bool,
    pub searched_up_to_hops: usize,
}

pub struct ReverseAdj {
    pub rev: HashMap<String, Vec<String>>,
}

impl ReverseAdj {
    pub fn build(gen: &GeniGenealogy) -> Self {
        let mut rev: HashMap<String, Vec<String>> = HashMap::with_capacity(gen.people.len());
        for (pid, p) in &gen.people {
            for nxt in p
                .parents
                .iter()
                .chain(p.spouses.iter())
                .chain(p.children.iter())
                .chain(p.siblings.iter())
            {
                rev.entry(nxt.clone()).or_default().push(pid.clone());
            }
        }
        Self { rev }
    }
}

fn person_neighbor_ids(p: &GeniPerson) -> Vec<String> {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut out = Vec::new();
    for nid in p
        .parents
        .iter()
        .chain(p.spouses.iter())
        .chain(p.children.iter())
        .chain(p.siblings.iter())
    {
        if seen.insert(nid.as_str()) {
            out.push(nid.clone());
        }
    }
    out
}

fn edge_label(gen: &GeniGenealogy, from_id: &str, to_id: &str) -> &'static str {
    let Some(p) = gen.people.get(from_id) else {
        return "relative";
    };
    let g = gen.people.get(to_id).and_then(|x| x.gender.as_deref());
    if p.parents.iter().any(|x| x == to_id) {
        return match g {
            Some("m") => "father",
            Some("f") => "mother",
            _ => "parent",
        };
    }
    if p.spouses.iter().any(|x| x == to_id) {
        return match g {
            Some("m") => "husband",
            Some("f") => "wife",
            _ => "spouse",
        };
    }
    if p.children.iter().any(|x| x == to_id) {
        return match g {
            Some("m") => "son",
            Some("f") => "daughter",
            _ => "child",
        };
    }
    if p.siblings.iter().any(|x| x == to_id) {
        return match g {
            Some("m") => "brother",
            Some("f") => "sister",
            _ => "sibling",
        };
    }
    "relative"
}

pub fn find_kinship_paths_detailed_with_rev(
    gen: &GeniGenealogy,
    rev_adj: &ReverseAdj,
    from_id: &str,
    to_id: &str,
    n: usize,
    opts: PathOptions,
) -> KinshipPathsResult {
    let target_count = n.max(1);
    if !gen.people.contains_key(from_id) || !gen.people.contains_key(to_id) {
        return KinshipPathsResult {
            paths: Vec::new(),
            min_hops: None,
            truncated: false,
            searched_up_to_hops: 0,
        };
    }
    if from_id == to_id {
        return KinshipPathsResult {
            paths: vec![vec![PathStep {
                id: from_id.to_string(),
                edge: "self".to_string(),
            }]],
            min_hops: Some(0),
            truncated: false,
            searched_up_to_hops: 0,
        };
    }

    let mut d_start: HashMap<&str, usize> = HashMap::new();
    d_start.insert(from_id, 0);
    let mut q: VecDeque<&str> = VecDeque::new();
    q.push_back(from_id);
    let mut min_dist: Option<usize> = None;

    while let Some(u) = q.pop_front() {
        let du = d_start[u];
        if min_dist.is_some_and(|m| du >= m) {
            break;
        }
        let Some(pu) = gen.people.get(u) else {
            continue;
        };
        for v in pu
            .parents
            .iter()
            .chain(pu.spouses.iter())
            .chain(pu.children.iter())
            .chain(pu.siblings.iter())
        {
            if let Some((vk, _)) = gen.people.get_key_value(v) {
                let vs = vk.as_str();
                if !d_start.contains_key(vs) {
                    d_start.insert(vs, du + 1);
                    if vs == to_id {
                        min_dist = Some(du + 1);
                    }
                    q.push_back(vs);
                }
            }
        }
    }

    let Some(min_d) = min_dist else {
        return KinshipPathsResult {
            paths: Vec::new(),
            min_hops: None,
            truncated: false,
            searched_up_to_hops: 0,
        };
    };

    let max_len = min_d + opts.max_extra_hops;
    let mut d_target: HashMap<&str, usize> = HashMap::new();
    d_target.insert(to_id, 0);
    let mut rq: VecDeque<&str> = VecDeque::new();
    rq.push_back(to_id);
    while let Some(u) = rq.pop_front() {
        let du = d_target[u];
        if du >= max_len {
            break;
        }
        if let Some(prevs) = rev_adj.rev.get(u) {
            for prev in prevs {
                if prev == from_id {
                    continue;
                }
                if let Some((pk, _)) = gen.people.get_key_value(prev) {
                    let ps = pk.as_str();
                    if !d_target.contains_key(ps) {
                        d_target.insert(ps, du + 1);
                        rq.push_back(ps);
                    }
                }
            }
        }
    }

    struct NbrEntry {
        ids: Vec<String>,
        set: HashSet<String>,
    }
    let mut nbr_cache: HashMap<String, NbrEntry> = HashMap::new();

    let mut all_id_paths: Vec<Vec<String>> = Vec::new();
    let mut visits = 0usize;
    let mut truncated = false;
    let mut searched_up_to = min_d;

    struct DfsState<'a> {
        gen: &'a GeniGenealogy,
        to_id: &'a str,
        target_len: usize,
        chordless: bool,
        max_visits: usize,
        max_paths_hard: usize,
        base_count: usize,
        d_target: &'a HashMap<&'a str, usize>,
        nbr_cache: &'a mut HashMap<String, NbrEntry>,
        path: Vec<String>,
        on_path: HashSet<String>,
        level_paths: Vec<Vec<String>>,
        visits: &'a mut usize,
        truncated: &'a mut bool,
    }

    fn dfs(st: &mut DfsState<'_>, cur: &str, hops: usize) {
        if *st.truncated {
            return;
        }
        *st.visits += 1;
        if *st.visits > st.max_visits {
            *st.truncated = true;
            return;
        }
        if cur == st.to_id {
            if hops == st.target_len {
                st.level_paths.push(st.path.clone());
                if st.base_count + st.level_paths.len() >= st.max_paths_hard {
                    *st.truncated = true;
                }
            }
            return;
        }
        if hops >= st.target_len {
            return;
        }
        let rem = st.target_len - hops;
        if !st.nbr_cache.contains_key(cur) {
            let ids = st
                .gen
                .people
                .get(cur)
                .map(person_neighbor_ids)
                .unwrap_or_default();
            let set: HashSet<String> = ids.iter().cloned().collect();
            st.nbr_cache.insert(cur.to_string(), NbrEntry { ids, set });
        }
        let nbrs = st.nbr_cache.get(cur).unwrap().ids.clone();

        for nxt in nbrs {
            if *st.truncated {
                return;
            }
            if !st.gen.people.contains_key(&nxt) || st.on_path.contains(&nxt) {
                continue;
            }
            if nxt != st.to_id {
                let Some(&dt) = st.d_target.get(nxt.as_str()) else {
                    continue;
                };
                if dt > rem - 1 {
                    continue;
                }
            } else if hops + 1 != st.target_len {
                continue;
            }
            if st.chordless {
                let mut has_chord = false;
                let plen = st.path.len();
                for k in 0..plen.saturating_sub(1) {
                    if k == 0 && nxt == st.to_id && hops >= 2 {
                        continue;
                    }
                    let pk = st.path[k].as_str();
                    if !st.nbr_cache.contains_key(pk) {
                        let ids = st
                            .gen
                            .people
                            .get(pk)
                            .map(person_neighbor_ids)
                            .unwrap_or_default();
                        let set: HashSet<String> = ids.iter().cloned().collect();
                        st.nbr_cache.insert(pk.to_string(), NbrEntry { ids, set });
                    }
                    if st.nbr_cache.get(pk).unwrap().set.contains(&nxt) {
                        has_chord = true;
                        break;
                    }
                }
                if has_chord {
                    continue;
                }
            }
            st.on_path.insert(nxt.clone());
            st.path.push(nxt.clone());
            dfs(st, &nxt, hops + 1);
            st.path.pop();
            st.on_path.remove(&nxt);
        }
    }

    for target_len in min_d..=max_len {
        searched_up_to = target_len;
        let mut on_path = HashSet::new();
        on_path.insert(from_id.to_string());
        let mut st = DfsState {
            gen,
            to_id,
            target_len,
            chordless: opts.chordless,
            max_visits: opts.max_visits,
            max_paths_hard: opts.max_paths_hard,
            base_count: all_id_paths.len(),
            d_target: &d_target,
            nbr_cache: &mut nbr_cache,
            path: vec![from_id.to_string()],
            on_path,
            level_paths: Vec::new(),
            visits: &mut visits,
            truncated: &mut truncated,
        };
        dfs(&mut st, from_id, 0);
        all_id_paths.extend(st.level_paths);
        if all_id_paths.len() >= target_count || truncated {
            break;
        }
    }

    let paths = all_id_paths
        .into_iter()
        .map(|id_path| {
            id_path
                .iter()
                .enumerate()
                .map(|(i, id)| PathStep {
                    id: id.clone(),
                    edge: if i == 0 {
                        "start".to_string()
                    } else {
                        edge_label(gen, &id_path[i - 1], id).to_string()
                    },
                })
                .collect()
        })
        .collect();

    KinshipPathsResult {
        paths,
        min_hops: Some(min_d),
        truncated,
        searched_up_to_hops: searched_up_to,
    }
}

pub fn find_kinship_paths_detailed(
    gen: &GeniGenealogy,
    from_id: &str,
    to_id: &str,
    n: usize,
    opts: PathOptions,
) -> KinshipPathsResult {
    let rev = ReverseAdj::build(gen);
    find_kinship_paths_detailed_with_rev(gen, &rev, from_id, to_id, n, opts)
}

pub fn shortest_kinship_paths(
    gen: &GeniGenealogy,
    from_id: &str,
    to_id: &str,
    n: usize,
    opts: PathOptions,
) -> Vec<Vec<PathStep>> {
    find_kinship_paths_detailed(gen, from_id, to_id, n, opts).paths
}

/// Backward-compatible single shortest kinship path between two profile IDs.
pub fn shortest_kinship_path(
    gen: &GeniGenealogy,
    from_id: &str,
    to_id: &str,
) -> Option<Vec<(String, String)>> {
    let res = find_kinship_paths_detailed(
        gen,
        from_id,
        to_id,
        1,
        PathOptions {
            chordless: false,
            ..Default::default()
        },
    );
    res.paths
        .into_iter()
        .next()
        .map(|p| p.into_iter().map(|s| (s.id, s.edge)).collect())
}

pub fn edge_generation_delta(edge: &str) -> isize {
    match edge {
        "father" | "mother" | "parent" => 1,
        "son" | "daughter" | "child" => -1,
        _ => 0,
    }
}

pub fn annotate_path_levels(steps: &[PathStep]) -> Vec<AnnotatedPathStep> {
    if steps.is_empty() {
        return Vec::new();
    }
    let mut g = 0isize;
    let mut min_g = 0isize;
    let mut raw: Vec<(&PathStep, isize)> = Vec::with_capacity(steps.len());
    for (i, s) in steps.iter().enumerate() {
        if i > 0 {
            g += edge_generation_delta(&s.edge);
        }
        if g < min_g {
            min_g = g;
        }
        raw.push((s, g));
    }
    raw.into_iter()
        .map(|(s, rg)| AnnotatedPathStep {
            id: s.id.clone(),
            edge: s.edge.clone(),
            level: (rg - min_g) as usize,
        })
        .collect()
}

// ---- Lineage Walk ----

/// Collect ancestors or descendants up to `max_depth`.
pub fn walk_lineage(
    gen: &GeniGenealogy,
    start_id: &str,
    ancestors: bool,
    max_depth: usize,
) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    if !gen.people.contains_key(start_id) {
        return out;
    }
    let mut seen = HashSet::new();
    let mut q = VecDeque::new();
    seen.insert(start_id.to_string());
    q.push_back((start_id.to_string(), 0usize));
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

// ---- Common Ancestors ----

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CommonAncestor {
    pub id: String,
    pub gen_a: usize,
    pub gen_b: usize,
    pub is_lowest: bool,
    pub lineage_a: Vec<String>,
    pub lineage_b: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommonAncestorsResult {
    pub max_generations: usize,
    pub ancestors_a: usize,
    pub ancestors_b: usize,
    pub common: Vec<CommonAncestor>,
}

fn collect_ancestors_with_depth<'a>(
    gen: &'a GeniGenealogy,
    start_id: &'a str,
    max_gen: usize,
) -> HashMap<&'a str, (usize, Option<&'a str>)> {
    let mut info: HashMap<&str, (usize, Option<&str>)> = HashMap::new();
    let Some((sk, _)) = gen.people.get_key_value(start_id) else {
        return info;
    };
    info.insert(sk.as_str(), (0, None));
    let mut q: VecDeque<&str> = VecDeque::new();
    q.push_back(sk.as_str());
    while let Some(cur) = q.pop_front() {
        let cur_depth = info[cur].0;
        if cur_depth >= max_gen {
            continue;
        }
        let Some(p) = gen.people.get(cur) else {
            continue;
        };
        for par in &p.parents {
            if let Some((pk, _)) = gen.people.get_key_value(par) {
                let ps = pk.as_str();
                if !info.contains_key(ps) {
                    info.insert(ps, (cur_depth + 1, Some(cur)));
                    q.push_back(ps);
                }
            }
        }
    }
    info
}

fn trace_ancestor_lineage(
    info: &HashMap<&str, (usize, Option<&str>)>,
    ancestor_id: &str,
) -> Vec<String> {
    let mut chain = Vec::new();
    let mut cur = Some(ancestor_id);
    let mut guard = HashSet::new();
    while let Some(c) = cur {
        if !guard.insert(c) {
            break;
        }
        chain.push(c.to_string());
        cur = info.get(c).and_then(|e| e.1);
    }
    chain.reverse();
    chain
}

pub fn find_common_ancestors(
    gen: &GeniGenealogy,
    id_a: &str,
    id_b: &str,
    max_generations: usize,
) -> CommonAncestorsResult {
    let max_gen = max_generations.clamp(1, 20);
    if !gen.people.contains_key(id_a) || !gen.people.contains_key(id_b) {
        return CommonAncestorsResult {
            max_generations: max_gen,
            ancestors_a: 0,
            ancestors_b: 0,
            common: Vec::new(),
        };
    }
    let map_a = collect_ancestors_with_depth(gen, id_a, max_gen);
    let map_b = collect_ancestors_with_depth(gen, id_b, max_gen);
    let common_ids: HashSet<&str> = map_a
        .keys()
        .copied()
        .filter(|aid| map_b.contains_key(aid))
        .collect();

    let mut common: Vec<CommonAncestor> = common_ids
        .iter()
        .map(|&aid| {
            let is_lowest = !gen
                .people
                .get(aid)
                .map(|p| p.children.iter().any(|c| common_ids.contains(c.as_str())))
                .unwrap_or(false);
            CommonAncestor {
                id: aid.to_string(),
                gen_a: map_a[aid].0,
                gen_b: map_b[aid].0,
                is_lowest,
                lineage_a: trace_ancestor_lineage(&map_a, aid),
                lineage_b: trace_ancestor_lineage(&map_b, aid),
            }
        })
        .collect();

    common.sort_by(|a, b| {
        b.is_lowest
            .cmp(&a.is_lowest)
            .then((a.gen_a + a.gen_b).cmp(&(b.gen_a + b.gen_b)))
            .then(a.gen_a.max(a.gen_b).cmp(&b.gen_a.max(b.gen_b)))
            .then_with(|| {
                let na = gen.people.get(&a.id).map(|p| p.name.as_str()).unwrap_or("");
                let nb = gen.people.get(&b.id).map(|p| p.name.as_str()).unwrap_or("");
                na.cmp(nb)
            })
    });

    CommonAncestorsResult {
        max_generations: max_gen,
        ancestors_a: map_a.len().saturating_sub(1),
        ancestors_b: map_b.len().saturating_sub(1),
        common,
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toml_parser_handles_people_and_unions() {
        let sample = r#"
root_id = "1"
spouse_root_id = "2"
scraped_at = "2026-12-28T00:00:00Z"
total_people = 2

[people.1]
id = "1"
name = "Prakruthi Hareesh"
gender = "f"
deceased = false
parents = ["10"]

[people."2"]
id = "2"
name = "Vishvas \"VV\""
parents = [
  "10",
]

[[unions]]
union_id = "u1"
partners = ["1", "2"]
children = []
"#;
        let gen = parse_genealogy_toml(sample).unwrap();
        assert_eq!(gen.total_people, 2);
        assert_eq!(gen.people["1"].name, "Prakruthi Hareesh");
        assert_eq!(gen.people["2"].name, "Vishvas \"VV\"");
        assert_eq!(gen.people["2"].parents, vec!["10"]);
        assert_eq!(gen.unions.len(), 1);
    }

    #[test]
    fn phonetic_fuzzy_and_regex_search() {
        let mut gen = GeniGenealogy::default();
        gen.people.insert(
            "1".into(),
            GeniPerson {
                id: "1".into(),
                name: "Prakruthi Hareesh".into(),
                ..Default::default()
            },
        );
        gen.people.insert(
            "2".into(),
            GeniPerson {
                id: "2".into(),
                name: "Madhukar Cavale".into(),
                rel_to_spouse: Some("Shruthi's cousin".into()),
                ..Default::default()
            },
        );
        gen.people.insert(
            "3".into(),
            GeniPerson {
                id: "3".into(),
                name: "Shruthi Viswanath".into(),
                ..Default::default()
            },
        );

        let hits = find_people(&gen, "prakRti harIsha");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, "1");

        let rx = find_people(&gen, "/^prakru.*har/i");
        assert_eq!(rx.len(), 1);
        assert_eq!(rx[0].id, "1");

        let shr = find_people(&gen, "shrutI");
        assert_eq!(shr[0].id, "3");
        assert!(find_people_with_options(&gen, "[bad", false, SearchOptions { fuzzy: true, regex: true }).is_err());
    }

    #[test]
    fn n_shortest_paths_ties_and_common_ancestors() {
        let mut gen = GeniGenealogy::default();
        for (id, nm, pars, chs, sibs) in [
            ("G", "Grand", vec![], vec!["P1", "P2"], vec![]),
            ("P1", "P1", vec!["G"], vec!["A"], vec!["P2"]),
            ("P2", "P2", vec!["G"], vec!["B"], vec!["P1"]),
            ("A", "A", vec!["P1"], vec![], vec![]),
            ("B", "B", vec!["P2"], vec![], vec![]),
        ] {
            gen.people.insert(
                id.into(),
                GeniPerson {
                    id: id.into(),
                    name: nm.into(),
                    parents: pars.into_iter().map(str::to_string).collect(),
                    children: chs.into_iter().map(str::to_string).collect(),
                    siblings: sibs.into_iter().map(str::to_string).collect(),
                    ..Default::default()
                },
            );
        }
        let res = find_kinship_paths_detailed(&gen, "A", "B", 3, PathOptions::default());
        // Shortest chordless A->P1->P2->B (3 hops), plus A->P1->G->P2->B has chord (P1,P2)
        assert_eq!(res.paths.len(), 1);
        assert_eq!(res.paths[0].len() - 1, 3);

        let ca = find_common_ancestors(&gen, "A", "B", 8);
        assert_eq!(ca.common.len(), 1);
        assert_eq!(ca.common[0].id, "G");
        assert!(ca.common[0].is_lowest);
    }
}
