//! Fast pure-Rust mail-stream deduplicator (cross-repo and intra-repo)
//! using normalized token hashing, winnowed 5-gram shingle inverted indexing,
//! and exact token-set Jaccard / containment verification.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use chrono::NaiveDate;
use rayon::prelude::*;
use regex::Regex;
use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use crate::mail_stream::reconciler::strip_archive_boilerplate;

fn md_autolink_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\[([^\]]+)\]\(([^)]+)\)").unwrap())
}

fn footer_line_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(concat!(
            r"(?i)(?:",
            r"to post a message,?\s+send it to:|",
            r"search archives at http://ramanuja\.org|",
            r"manage your subscription at http://www\.egroups\.com|",
            r"bhakti-list@egroups\.com|",
            r"srimate ramanujaya namah|-\s*srImate rAmAnujAya namaH\s*-|",
            r"yahoo!\s*groups\s*links|",
            r"your use of yahoo!\s*groups is subject to|",
            r"to visit your group on the web|",
            r"to unsubscribe from this group|",
            r"groups\.yahoo\.com/group/|",
            r"^[-_=~*]{10,}$",
            r")"
        ))
        .unwrap()
    })
}

fn date_from_banner_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\[\[[^\]]*?(\d{4})-(\d{2})-(\d{2})").unwrap())
}

fn date_from_path_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?:^|/)(\d{4})/(\d{2})/(\d{2})/").unwrap())
}

#[inline]
fn fnv1a_u64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

#[inline]
fn hash_shingle(tokens: &[u64]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &t in tokens {
        h ^= t;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// Strip mail-stream boilerplate, autolink duplicates, and list footers, then tokenize.
/// Returns `(all_token_hashes, digit_token_sequence_hash)`.
pub fn normalize_and_tokenize(md_text: &str) -> (Vec<u64>, u64) {
    let stripped = strip_archive_boilerplate(md_text);
    let mut kept_lines = Vec::new();
    for line in stripped.lines() {
        let trimmed = line.trim();
        if footer_line_re().is_match(trimmed) {
            continue;
        }
        kept_lines.push(trimmed);
    }
    let joined = kept_lines.join(" ");
    // Replace `[text](url)` with `text` if `text == url` (or contains http), else `text url`
    let unlinked = md_autolink_re().replace_all(&joined, |caps: &regex::Captures| {
        let txt = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        let url = caps.get(2).map(|m| m.as_str()).unwrap_or("");
        if txt == url || txt.trim_start_matches("http://") == url.trim_start_matches("https://") {
            txt.to_string()
        } else {
            format!("{txt} {url}")
        }
    });

    let mut tokens = Vec::new();
    let mut num_tokens = Vec::new();
    let mut cur = String::new();
    for ch in unlinked.chars() {
        if ch.is_alphanumeric() {
            for lc in ch.to_lowercase() {
                cur.push(lc);
            }
        } else if !cur.is_empty() {
            let h = fnv1a_u64(cur.as_bytes());
            if cur.chars().any(|c| c.is_ascii_digit()) {
                num_tokens.push(h);
            }
            tokens.push(h);
            cur.clear();
        }
    }
    if !cur.is_empty() {
        let h = fnv1a_u64(cur.as_bytes());
        if cur.chars().any(|c| c.is_ascii_digit()) {
            num_tokens.push(h);
        }
        tokens.push(h);
    }
    let num_hash = hash_shingle(&num_tokens);
    (tokens, num_hash)
}

/// Winnowing over 5-gram token hashes (k=5, window=4) -> sorted unique fingerprints.
pub fn winnow_shingles(tokens: &[u64], k: usize, window: usize) -> Vec<u64> {
    if tokens.len() < k {
        return Vec::new();
    }
    let shingles: Vec<u64> = tokens.windows(k).map(hash_shingle).collect();
    if shingles.len() <= window {
        let mut out = shingles;
        out.sort_unstable();
        out.dedup();
        return out;
    }
    let mut fps = Vec::with_capacity(shingles.len() / 2);
    let mut prev_min_idx = usize::MAX;
    for start in 0..=shingles.len() - window {
        let mut min_val = u64::MAX;
        let mut min_idx = start;
        for i in start..start + window {
            // Rightmost minimum on ties (classic Schleimer winnowing)
            if shingles[i] <= min_val {
                min_val = shingles[i];
                min_idx = i;
            }
        }
        if min_idx != prev_min_idx {
            fps.push(min_val);
            prev_min_idx = min_idx;
        }
    }
    fps.sort_unstable();
    fps.dedup();
    fps
}

#[derive(Debug, Clone)]
pub struct MailDoc {
    pub path: PathBuf,
    pub topic_dir: PathBuf,
    pub topic_id: String,
    pub topic_post_count: usize,
    pub is_guest: bool,
    pub date: Option<NaiveDate>,
    pub subject_prefix: String,
    pub raw_len: usize,
    pub token_count: usize,
    pub exact_hash: u64,
    pub num_hash: u64,
    pub unique_tokens: Vec<u64>,
    pub shingles: Vec<u64>,
}

fn load_mail_docs(root: &Path, workers: usize) -> Vec<MailDoc> {
    let mut md_paths = Vec::new();
    let mut dir_counts: HashMap<PathBuf, usize> = HashMap::new();
    for ent in WalkDir::new(root).into_iter().filter_map(|e| e.ok()) {
        if !ent.file_type().is_file() {
            continue;
        }
        let path = ent.path();
        if path.extension().and_then(|s| s.to_str()) != Some("md") {
            continue;
        }
        let fname = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if fname == "_index.md" || fname == "README.md" {
            continue;
        }
        if path.components().any(|c| c.as_os_str() == ".git") {
            continue;
        }
        if let Some(parent) = path.parent() {
            *dir_counts.entry(parent.to_path_buf()).or_insert(0) += 1;
        }
        md_paths.push(path.to_path_buf());
    }
    md_paths.sort();

    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(workers.max(1))
        .build()
        .unwrap();

    pool.install(|| {
        md_paths
            .par_iter()
            .filter_map(|path| {
                let raw = fs::read_to_string(path).ok()?;
                let (tokens, num_hash) = normalize_and_tokenize(&raw);
                let token_count = tokens.len();
                let exact_hash = hash_shingle(&tokens);
                let shingles = winnow_shingles(&tokens, 5, 4);
                let mut unique_tokens = tokens;
                unique_tokens.sort_unstable();
                unique_tokens.dedup();

                let topic_dir = path.parent()?.to_path_buf();
                let topic_post_count = dir_counts.get(&topic_dir).copied().unwrap_or(1);
                let dname = topic_dir
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("");
                let (subj, tid) = dname
                    .rsplit_once("__")
                    .map(|(a, b)| (a.to_string(), b.to_string()))
                    .unwrap_or_else(|| (dname.to_string(), dname.to_string()));
                let subject_prefix: String = subj.to_lowercase().chars().take(24).collect();

                let fname = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
                let fname_lc = fname.to_lowercase();
                let is_guest = fname_lc.contains("_guest") || fname_lc.contains("unknown_sender");

                let rel_str = path.to_string_lossy();
                let date = date_from_banner_re()
                    .captures(&raw)
                    .and_then(|c| {
                        NaiveDate::from_ymd_opt(
                            c[1].parse().ok()?,
                            c[2].parse().ok()?,
                            c[3].parse().ok()?,
                        )
                    })
                    .or_else(|| {
                        date_from_path_re().captures(&rel_str).and_then(|c| {
                            NaiveDate::from_ymd_opt(
                                c[1].parse().ok()?,
                                c[2].parse().ok()?,
                                c[3].parse().ok()?,
                            )
                        })
                    });

                Some(MailDoc {
                    path: path.clone(),
                    topic_dir,
                    topic_id: tid,
                    topic_post_count,
                    is_guest,
                    date,
                    subject_prefix,
                    raw_len: raw.len(),
                    token_count,
                    exact_hash,
                    num_hash,
                    unique_tokens,
                    shingles,
                })
            })
            .collect()
    })
}

/// Intersection size of two sorted `u64` slices.
pub fn sorted_intersection_count(a: &[u64], b: &[u64]) -> usize {
    let (mut i, mut j, mut cnt) = (0, 0, 0);
    while i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => {
                cnt += 1;
                i += 1;
                j += 1;
            }
        }
    }
    cnt
}

pub fn token_similarity(a: &[u64], b: &[u64]) -> (f64, f64, f64) {
    if a.is_empty() || b.is_empty() {
        return (0.0, 0.0, 0.0);
    }
    let inter = sorted_intersection_count(a, b);
    let union = a.len() + b.len() - inter;
    let jaccard = inter as f64 / union.max(1) as f64;
    let cont_a = inter as f64 / a.len() as f64;
    let cont_b = inter as f64 / b.len() as f64;
    (jaccard, cont_a, cont_b)
}

fn dates_within(a: Option<NaiveDate>, b: Option<NaiveDate>, max_days: i64) -> bool {
    match (a, b) {
        (Some(da), Some(db)) => (da - db).num_days().abs() <= max_days,
        _ => false,
    }
}

fn is_cross_repo_match(target: &MailDoc, canon: &MailDoc, min_jaccard: f64) -> Option<(f64, &'static str)> {
    if target.token_count == 0 || canon.token_count == 0 {
        return None;
    }
    if target.exact_hash == canon.exact_hash {
        if target.token_count >= 8
            || (target.token_count >= 3
                && (dates_within(target.date, canon.date, 14)
                    || target.subject_prefix == canon.subject_prefix))
        {
            return Some((1.0, "exact_hash"));
        }
        return None;
    }
    let (jacc, cont_t, cont_c) = token_similarity(&target.unique_tokens, &canon.unique_tokens);
    let min_u = target.unique_tokens.len().min(canon.unique_tokens.len());
    let max_u = target.unique_tokens.len().max(canon.unique_tokens.len());
    let ratio = max_u as f64 / min_u.max(1) as f64;

    if jacc >= min_jaccard && min_u >= 15 {
        return Some((jacc, "jaccard"));
    }
    // Wrapped header/footer tolerance (e.g., Yahoo Groups header vs clean ramanuja.org)
    if cont_t.max(cont_c) >= 0.95 && ratio <= 1.40 && min_u >= 25 {
        return Some((jacc, "contained_wrapper"));
    }
    None
}

fn is_intra_repo_match(a: &MailDoc, b: &MailDoc, min_jaccard: f64) -> Option<(f64, &'static str)> {
    if a.token_count == 0 || b.token_count == 0 {
        return None;
    }
    let same_topic = a.topic_dir == b.topic_dir;
    if a.exact_hash == b.exact_hash {
        if a.token_count >= 15
            || (a.token_count >= 5
                && (dates_within(a.date, b.date, 3) || a.subject_prefix == b.subject_prefix))
        {
            return Some((1.0, "exact_hash"));
        }
        return None;
    }
    let (jacc, cont_a, cont_b) = token_similarity(&a.unique_tokens, &b.unique_tokens);
    let min_u = a.unique_tokens.len().min(b.unique_tokens.len());
    let max_u = a.unique_tokens.len().max(b.unique_tokens.len());
    let ratio = max_u as f64 / min_u.max(1) as f64;

    if same_topic {
        // Within the same topic, only prune near-identical accidental double-imports
        if jacc >= 0.94 && min_u >= 20 {
            return Some((jacc, "same_topic_dup"));
        }
        return None;
    }
    // Near-duplicate across topics: require date proximity (<= 3 days) and identical numeric tokens
    // so weekly announcements / numbered series parts are never merged.
    if !dates_within(a.date, b.date, 3) || a.num_hash != b.num_hash {
        return None;
    }
    if jacc >= min_jaccard && min_u >= 20 {
        return Some((jacc, "jaccard"));
    }
    if cont_a.max(cont_b) >= 0.96 && ratio <= 1.25 && min_u >= 25 {
        return Some((jacc, "contained_near_date"));
    }
    None
}

fn better_doc(a: &MailDoc, b: &MailDoc) -> bool {
    // Prefer multi-post topic > non-guest author > longer post > earlier date > smaller path
    (
        a.topic_post_count,
        !a.is_guest,
        a.token_count,
        a.raw_len,
    ) > (
        b.topic_post_count,
        !b.is_guest,
        b.token_count,
        b.raw_len,
    ) || (
        a.topic_post_count == b.topic_post_count
            && a.is_guest == b.is_guest
            && a.token_count == b.token_count
            && a.raw_len == b.raw_len
            && a.path < b.path
    )
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DedupMatchSample {
    pub kind: String,
    pub reason: String,
    pub jaccard: f64,
    pub drop_path: String,
    pub keep_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DedupReport {
    pub target_docs_total: usize,
    pub canonical_docs_total: usize,
    pub cross_repo_exact: usize,
    pub cross_repo_near: usize,
    pub intra_repo_exact: usize,
    pub intra_repo_near: usize,
    pub total_to_delete: usize,
    pub remaining_docs: usize,
    pub deleted_files: usize,
    pub removed_empty_dirs: usize,
    pub dry_run: bool,
    pub samples: Vec<DedupMatchSample>,
}

#[derive(Debug, Clone)]
pub struct DedupConfig {
    pub target_dir: PathBuf,
    pub canonical_dirs: Vec<PathBuf>,
    pub dedup_internal: bool,
    pub cross_min_jaccard: f64,
    pub intra_min_jaccard: f64,
    pub workers: usize,
    pub apply: bool,
    pub report_path: Option<PathBuf>,
}

impl Default for DedupConfig {
    fn default() -> Self {
        Self {
            target_dir: PathBuf::from("/home/vvasuki/gitland/hindu-comm/mail_stream/india-divine-sv"),
            canonical_dirs: vec![PathBuf::from(
                "/home/vvasuki/gitland/hindu-comm/mail_stream/rAmAnuja_org",
            )],
            dedup_internal: true,
            cross_min_jaccard: 0.85,
            intra_min_jaccard: 0.88,
            workers: 2,
            apply: false,
            report_path: None,
        }
    }
}

struct UnionFind {
    parent: Vec<usize>,
}

impl UnionFind {
    fn new(n: usize) -> Self {
        Self {
            parent: (0..n).collect(),
        }
    }
    fn find(&mut self, mut x: usize) -> usize {
        while self.parent[x] != x {
            self.parent[x] = self.parent[self.parent[x]];
            x = self.parent[x];
        }
        x
    }
    fn union(&mut self, a: usize, b: usize) {
        let ra = self.find(a);
        let rb = self.find(b);
        if ra != rb {
            self.parent[rb] = ra;
        }
    }
}

pub fn run_dedup(cfg: &DedupConfig) -> Result<DedupReport, String> {
    eprintln!("Loading target docs from {}...", cfg.target_dir.display());
    let target_docs = load_mail_docs(&cfg.target_dir, cfg.workers);
    eprintln!("Loaded {} target docs.", target_docs.len());

    let mut canonical_docs = Vec::new();
    for cdir in &cfg.canonical_dirs {
        eprintln!("Loading canonical docs from {}...", cdir.display());
        let docs = load_mail_docs(cdir, cfg.workers);
        eprintln!("Loaded {} canonical docs from {}.", docs.len(), cdir.display());
        canonical_docs.extend(docs);
    }

    let mut drop_target: Vec<Option<(usize, f64, &'static str, bool)>> =
        vec![None; target_docs.len()];
    let mut cross_exact = 0usize;
    let mut cross_near = 0usize;
    let mut samples: Vec<DedupMatchSample> = Vec::new();

    if !canonical_docs.is_empty() {
        let mut canon_exact: HashMap<u64, Vec<usize>> = HashMap::new();
        let mut canon_shingle_idx: HashMap<u64, Vec<usize>> = HashMap::new();
        for (ci, cdoc) in canonical_docs.iter().enumerate() {
            canon_exact.entry(cdoc.exact_hash).or_default().push(ci);
            for &sh in &cdoc.shingles {
                canon_shingle_idx.entry(sh).or_default().push(ci);
            }
        }
        // Drop overly frequent boilerplate shingles
        canon_shingle_idx.retain(|_, v| v.len() <= 80);

        for (ti, tdoc) in target_docs.iter().enumerate() {
            // 1) Exact match
            if let Some(cands) = canon_exact.get(&tdoc.exact_hash) {
                for &ci in cands {
                    if let Some((jacc, reason)) =
                        is_cross_repo_match(tdoc, &canonical_docs[ci], cfg.cross_min_jaccard)
                    {
                        drop_target[ti] = Some((ci, jacc, reason, true));
                        cross_exact += 1;
                        if samples.iter().filter(|s| s.kind == "cross_exact").count() < 15 {
                            samples.push(DedupMatchSample {
                                kind: "cross_exact".into(),
                                reason: reason.into(),
                                jaccard: jacc,
                                drop_path: tdoc.path.to_string_lossy().into_owned(),
                                keep_path: canonical_docs[ci].path.to_string_lossy().into_owned(),
                            });
                        }
                        break;
                    }
                }
            }
            if drop_target[ti].is_some() || tdoc.token_count < 15 {
                continue;
            }
            // 2) Shingle near-duplicate match
            let mut hit_counts: HashMap<usize, usize> = HashMap::new();
            for &sh in &tdoc.shingles {
                if let Some(postings) = canon_shingle_idx.get(&sh) {
                    for &ci in postings {
                        *hit_counts.entry(ci).or_insert(0) += 1;
                    }
                }
            }
            let mut cands: Vec<(usize, usize)> =
                hit_counts.into_iter().filter(|&(_, h)| h >= 2).collect();
            cands.sort_unstable_by(|a, b| b.1.cmp(&a.1));
            cands.truncate(8);

            let mut best: Option<(usize, f64, &'static str)> = None;
            for (ci, _) in cands {
                if let Some((jacc, reason)) =
                    is_cross_repo_match(tdoc, &canonical_docs[ci], cfg.cross_min_jaccard)
                {
                    if best.map(|b| jacc > b.1).unwrap_or(true) {
                        best = Some((ci, jacc, reason));
                    }
                }
            }
            if let Some((ci, jacc, reason)) = best {
                drop_target[ti] = Some((ci, jacc, reason, false));
                cross_near += 1;
                if samples.iter().filter(|s| s.kind == "cross_near").count() < 25 {
                    samples.push(DedupMatchSample {
                        kind: "cross_near".into(),
                        reason: reason.into(),
                        jaccard: jacc,
                        drop_path: tdoc.path.to_string_lossy().into_owned(),
                        keep_path: canonical_docs[ci].path.to_string_lossy().into_owned(),
                    });
                }
            }
        }
    }

    // Pass 2: Intra-repo deduplication among surviving target docs
    let mut intra_exact = 0usize;
    let mut intra_near = 0usize;
    let mut intra_drops: HashMap<usize, (usize, f64, &'static str)> = HashMap::new();

    if cfg.dedup_internal {
        let surviving: Vec<usize> = (0..target_docs.len())
            .filter(|&i| drop_target[i].is_none())
            .collect();
        let mut uf = UnionFind::new(target_docs.len());
        let mut edge_info: HashMap<(usize, usize), (f64, &'static str)> = HashMap::new();

        // Exact hash groups
        let mut exact_groups: HashMap<u64, Vec<usize>> = HashMap::new();
        let mut shingle_idx: HashMap<u64, Vec<usize>> = HashMap::new();
        for &ti in &surviving {
            let doc = &target_docs[ti];
            exact_groups.entry(doc.exact_hash).or_default().push(ti);
            for &sh in &doc.shingles {
                shingle_idx.entry(sh).or_default().push(ti);
            }
        }
        shingle_idx.retain(|_, v| v.len() >= 2 && v.len() <= 60);

        for (_, grp) in exact_groups {
            if grp.len() < 2 {
                continue;
            }
            for w in grp.windows(2) {
                let (a, b) = (w[0], w[1]);
                if let Some((jacc, reason)) =
                    is_intra_repo_match(&target_docs[a], &target_docs[b], cfg.intra_min_jaccard)
                {
                    uf.union(a, b);
                    let key = (a.min(b), a.max(b));
                    edge_info.insert(key, (jacc, reason));
                }
            }
        }

        // Near-duplicate shingle candidates
        for &ti in &surviving {
            let tdoc = &target_docs[ti];
            if tdoc.token_count < 20 {
                continue;
            }
            let mut hit_counts: HashMap<usize, usize> = HashMap::new();
            for &sh in &tdoc.shingles {
                if let Some(postings) = shingle_idx.get(&sh) {
                    for &oi in postings {
                        if oi > ti {
                            *hit_counts.entry(oi).or_insert(0) += 1;
                        }
                    }
                }
            }
            let mut cands: Vec<(usize, usize)> =
                hit_counts.into_iter().filter(|&(_, h)| h >= 2).collect();
            cands.sort_unstable_by(|a, b| b.1.cmp(&a.1));
            cands.truncate(10);

            for (oi, _) in cands {
                if uf.find(ti) == uf.find(oi) {
                    continue;
                }
                if let Some((jacc, reason)) =
                    is_intra_repo_match(tdoc, &target_docs[oi], cfg.intra_min_jaccard)
                {
                    uf.union(ti, oi);
                    edge_info.insert((ti, oi), (jacc, reason));
                }
            }
        }

        // Group connected components and pick one winner per component
        let mut comps: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for &ti in &surviving {
            let root = uf.find(ti);
            comps.entry(root).or_default().push(ti);
        }
        for (_, members) in comps {
            if members.len() < 2 {
                continue;
            }
            let mut winner = members[0];
            for &m in &members[1..] {
                if better_doc(&target_docs[m], &target_docs[winner]) {
                    winner = m;
                }
            }
            for &m in &members {
                if m == winner {
                    continue;
                }
                let is_exact = target_docs[m].exact_hash == target_docs[winner].exact_hash;
                let (jacc, reason) = if is_exact {
                    intra_exact += 1;
                    (1.0, "exact_hash")
                } else {
                    intra_near += 1;
                    let key = (m.min(winner), m.max(winner));
                    edge_info
                        .get(&key)
                        .copied()
                        .unwrap_or_else(|| {
                            let (j, _, _) = token_similarity(
                                &target_docs[m].unique_tokens,
                                &target_docs[winner].unique_tokens,
                            );
                            (j, "component_near")
                        })
                };
                intra_drops.insert(m, (winner, jacc, reason));
                let kind = if is_exact { "intra_exact" } else { "intra_near" };
                if samples.iter().filter(|s| s.kind == kind).count() < 20 {
                    samples.push(DedupMatchSample {
                        kind: kind.into(),
                        reason: reason.into(),
                        jaccard: jacc,
                        drop_path: target_docs[m].path.to_string_lossy().into_owned(),
                        keep_path: target_docs[winner].path.to_string_lossy().into_owned(),
                    });
                }
            }
        }
    }

    let total_to_delete = cross_exact + cross_near + intra_drops.len();
    let mut deleted_files = 0usize;
    let mut removed_empty_dirs = 0usize;

    if cfg.apply && total_to_delete > 0 {
        let mut parent_dirs_to_prune: HashSet<PathBuf> = HashSet::new();
        for (ti, tdoc) in target_docs.iter().enumerate() {
            if drop_target[ti].is_some() || intra_drops.contains_key(&ti) {
                if fs::remove_file(&tdoc.path).is_ok() {
                    deleted_files += 1;
                    if let Some(p) = tdoc.path.parent() {
                        parent_dirs_to_prune.insert(p.to_path_buf());
                    }
                }
            }
        }
        // Bottom-up prune empty dirs up to target_dir
        let mut dirs: Vec<PathBuf> = parent_dirs_to_prune.into_iter().collect();
        dirs.sort_by(|a, b| b.components().count().cmp(&a.components().count()));
        for d in dirs {
            let mut cur = d;
            while cur != cfg.target_dir && cur.starts_with(&cfg.target_dir) {
                if fs::remove_dir(&cur).is_ok() {
                    removed_empty_dirs += 1;
                    match cur.parent() {
                        Some(p) => cur = p.to_path_buf(),
                        None => break,
                    }
                } else {
                    break;
                }
            }
        }
    }

    let rep = DedupReport {
        target_docs_total: target_docs.len(),
        canonical_docs_total: canonical_docs.len(),
        cross_repo_exact: cross_exact,
        cross_repo_near: cross_near,
        intra_repo_exact: intra_exact,
        intra_repo_near: intra_near,
        total_to_delete,
        remaining_docs: target_docs.len().saturating_sub(total_to_delete),
        deleted_files,
        removed_empty_dirs,
        dry_run: !cfg.apply,
        samples,
    };

    if let Some(rp) = &cfg.report_path {
        if let Some(p) = rp.parent() {
            let _ = fs::create_dir_all(p);
        }
        fs::write(rp, serde_json::to_string_pretty(&rep).unwrap()).map_err(|e| e.to_string())?;
    }

    Ok(rep)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cross_repo_and_intra_repo_dedup() {
        let tmp = tempfile::tempdir().unwrap();
        let canon = tmp.path().join("rAmAnuja_org");
        let target = tmp.path().join("india-divine-sv");

        let body_a = "We are now in the month of kaartthigai and here is another great week for sri vaishnavaas. Thirup paaNaazhvaar life is illustrative of what sri vaishnavaas have always considered important being a servant of Lord servants.";
        let canon_dir = canon.join("bhakti-list/1994/11/13/Thirumangai__0090");
        fs::create_dir_all(&canon_dir).unwrap();
        fs::write(
            canon_dir.join("000_Parthasarati_Dileepan.md"),
            format!("+++\ntitle = \"000 Parthasarati Dileepan\"\n+++\n[[Parthasarati Dileepan\tSun Nov 13 1994 [Source](https://www.ramanuja.org/x)]]\n\n{body_a}\n\n--------------------------------------------------------------\n- SrImate rAmAnujAya namaH -\nTo Post a message, send it to: bhakti-list@eGroups.com\n"),
        )
        .unwrap();

        // Duplicate in target vs canonical
        let t_dup_canon = target.join("1994/11/13/Thirumangai__1035217");
        fs::create_dir_all(&t_dup_canon).unwrap();
        fs::write(
            t_dup_canon.join("000_Guest.md"),
            format!("+++\ntitle = \"000 Guest\"\n+++\n[[Guest\t1994-11-13, 14:17:00 [Source](https://www.indiadivine.org/x)]]\n\n{body_a}\n"),
        )
        .unwrap();

        // Unique post duplicated internally across two topics (one single-post, one 2-post thread)
        let body_b = "Details of Srimad Azhagiya Singar sancharam till Deepavali are available at http://www.ahobilamutt.org/schedule.html for all sishyas and bhagavatas to attend.";
        let t_single = target.join("2003/09/11/Sancharam__1558342");
        fs::create_dir_all(&t_single).unwrap();
        fs::write(
            t_single.join("000_Guest.md"),
            format!("+++\ntitle = \"000 Guest\"\n+++\n[[Guest\t2003-09-11 [Source](https://www.indiadivine.org/y1)]]\n\n{body_b}\n"),
        )
        .unwrap();

        let t_thread = target.join("2003/09/11/Sancharam__1558380");
        fs::create_dir_all(&t_thread).unwrap();
        fs::write(
            t_thread.join("000_Guest.md"),
            format!("+++\ntitle = \"000 Guest\"\n+++\n[[Guest\t2003-09-11 [Source](https://www.indiadivine.org/y2)]]\n\n{body_b}\n"),
        )
        .unwrap();
        fs::write(
            t_thread.join("001_Reply.md"),
            "+++\ntitle = \"001 Reply\"\n+++\n[[Reply\t2003-09-12 [Source](https://www.indiadivine.org/y3)]]\n\nThank you very much for posting the sancharam schedule details for all devotees in Chennai.\n",
        )
        .unwrap();

        let cfg = DedupConfig {
            target_dir: target.clone(),
            canonical_dirs: vec![canon.clone()],
            dedup_internal: true,
            apply: true,
            ..Default::default()
        };
        let rep = run_dedup(&cfg).unwrap();
        assert_eq!(rep.cross_repo_exact + rep.cross_repo_near, 1);
        assert_eq!(rep.intra_repo_exact, 1);
        assert_eq!(rep.deleted_files, 2);
        assert_eq!(rep.remaining_docs, 2);
        assert!(!t_dup_canon.exists());
        assert!(!t_single.exists());
        assert!(t_thread.join("000_Guest.md").exists());
        assert!(t_thread.join("001_Reply.md").exists());
    }

    #[test]
    fn test_weekly_announcements_not_merged() {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("india-divine-sv");
        let d1 = target.join("1999/08/12/Code_Aug_14__1541560");
        let d2 = target.join("1999/08/27/Code_Aug_28__1541646");
        fs::create_dir_all(&d1).unwrap();
        fs::create_dir_all(&d2).unwrap();
        fs::write(
            d1.join("000_Guest.md"),
            "+++\ntitle = \"000 Guest\"\n+++\n[[Guest\t1999-08-12, 22:10:00 [Source](https://www.indiadivine.org/1)]]\n\nThe code for Aug 14th Saturday upanyasam was sent out earlier today. Please contact me if you registered for the upanyasam.\n",
        )
        .unwrap();
        fs::write(
            d2.join("000_Guest.md"),
            "+++\ntitle = \"000 Guest\"\n+++\n[[Guest\t1999-08-27, 03:29:00 [Source](https://www.indiadivine.org/2)]]\n\nThe code for Aug 28th Saturday upanyasam was sent out earlier today. Please contact me if you registered for the upanyasam.\n",
        )
        .unwrap();

        let cfg = DedupConfig {
            target_dir: target.clone(),
            canonical_dirs: vec![],
            dedup_internal: true,
            apply: true,
            ..Default::default()
        };
        let rep = run_dedup(&cfg).unwrap();
        assert_eq!(rep.total_to_delete, 0);
        assert_eq!(rep.remaining_docs, 2);
    }
}
