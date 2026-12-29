//! Classify and mark religious/community `denomination` metadata in `janaH/` profiles,
//! especially Hebbar Śrīvaiṣṇava (Iyengar) clansfolk via Geni genealogy graph, lineage paths,
//! WhatsApp denomination groups, and profile text.

use crate::hugo_site::janah_xetrasha::parse_jana_file;
use crate::scraping::geni::{
    genealogy_kinship_url, genealogy_person_url, load_genealogy, GeniGenealogy,
};
use crate::scraping::whatsapp::{
    extract_phone_keys, load_db_lookup, open_ro, phone_key_from_str, resolve_dump_dir,
    resolve_jid_details, run_sync,
};
use regex::Regex;
use sanscript::normalize_indic_token;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use walkdir::WalkDir;

pub const DEFAULT_GENI_REL: &str =
    "gitland/vishvAsa/vishvAsa.github.io/static/interests/private/genealogy/geni_tree.toml.gz";

const COMMON_STOP_TOKENS: &[&str] = &[
    "iyengar",
    "aiyangar",
    "aaiyangar",
    "iyer",
    "sharma",
    "sarma",
    "shastri",
    "sastri",
    "rao",
    "murthy",
    "murthi",
    "acharya",
    "achar",
    "kumar",
    "kumari",
    "devi",
    "bhat",
    "bhatta",
    "prasad",
    "krishna",
    "rama",
    "raman",
    "srinivas",
    "srinivasa",
    "srinivasan",
    "venkatesh",
    "venkat",
    "narasimha",
    "lakshmi",
    "narayana",
    "subramanian",
    "sundaram",
    "rajan",
    "ramanuja",
    "ramanujan",
    "desikan",
    "rangarajan",
    "raghavan",
    "swamy",
    "swami",
    "madhava",
    "raghavendra",
    "mrs",
    "miss",
    "smt",
    "sri",
    "late",
    "private",
    "ananta",
    "narayan",
    "balaji",
    "shiva",
    "vijay",
    "ajay",
    "anand",
    "kiran",
    "suresh",
    "ramesh",
    "prakash",
    "jaya",
    "ashok",
    "vinay",
];

const HEBBAR_DISTINCTIVE_TOKENS: &[&str] = &[
    "kadaba",
    "setlur",
    "ambuga",
    "attavar",
    "gorur",
    "hiremagalur",
    "sargoor",
    "nonavinakere",
    "nuggehalli",
    "mavanur",
    "varayur",
    "kogode",
    "shantigrama",
    "grama",
    "srinivasmurthy",
    "shalvapille",
    "deshikachar",
    "rangasvami",
    "rangaraja",
    "vasuki",
    "shamanna",
    "srivatsan",
    "jagadeesh",
    "sheshadri",
    "shashikala",
    "vaishvaasi",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WaDenomGroup {
    HebbarClan,
    Iyengar,
    Vadakalai,
    Srivaishnava,
    Smarta,
}

#[derive(Debug, Clone)]
pub struct GeniHebbarMatch {
    pub geni_id: String,
    pub geni_name: String,
    pub rel_to_root: Option<String>,
    pub matched_by: String,
}

#[derive(Debug, Clone)]
struct GeniCandidate {
    id: String,
    name: String,
    tokens: HashSet<String>,
    rel_to_root: Option<String>,
    has_hebbar_marker: bool,
    deceased: bool,
    birth_year: Option<i32>,
}

#[derive(Debug, Clone)]
struct RelCandidate {
    id: String,
    name: String,
    rel_to_root: String,
    fam_text: String,
    norms: Vec<String>,
}

#[derive(Debug, Default)]
pub struct HebbarClanIndex {
    ids: HashSet<String>,
    root_id: String,
    candidates: Vec<GeniCandidate>,
    by_token: HashMap<String, Vec<usize>>,
    rel_candidates: Vec<RelCandidate>,
    all_people_names: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DenominationItem {
    pub rel_path: String,
    pub title: String,
    pub previous: Option<String>,
    pub denomination: String,
    pub reason: String,
    pub geni_id: Option<String>,
    pub genealogy_url: Option<String>,
    pub updated: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DenominationReport {
    pub janah_dir: String,
    pub total_files: usize,
    pub classified: usize,
    pub geni_linked: usize,
    pub updated: usize,
    pub unchanged: usize,
    pub unclassified: usize,
    pub counts_by_denomination: BTreeMap<String, usize>,
    pub items: Vec<DenominationItem>,
    pub unclassified_sample: Vec<String>,
}

pub fn default_geni_file() -> PathBuf {
    if let Ok(home) = std::env::var("HOME") {
        PathBuf::from(home).join(DEFAULT_GENI_REL)
    } else {
        PathBuf::from(DEFAULT_GENI_REL)
    }
}

fn ascii_alpha_tokens(s: &str) -> Vec<String> {
    let folded = sanscript::transliterate(s, sanscript::Scheme::Devanagari, sanscript::Scheme::Iast);
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in folded.to_lowercase().chars() {
        let mapped = match ch {
            'ā' => Some('a'),
            'ī' => Some('i'),
            'ū' => Some('u'),
            'ṛ' | 'ṝ' => Some('r'),
            'ḷ' => Some('l'),
            'ś' | 'ṣ' => Some('s'),
            'ṇ' | 'ñ' | 'ṅ' => Some('n'),
            'ṭ' => Some('t'),
            'ḍ' => Some('d'),
            'ḥ' | 'ṃ' => None,
            c if c.is_ascii_alphabetic() => Some(c),
            _ => {
                if cur.len() >= 4 {
                    out.push(std::mem::take(&mut cur));
                } else {
                    cur.clear();
                }
                continue;
            }
        };
        if let Some(m) = mapped {
            cur.push(m);
        }
    }
    if cur.len() >= 4 {
        out.push(cur);
    }
    out
}

/// Build the Hebbar Iyengar clan index from a `GeniGenealogy` graph by walking outward from
/// `root_id` (`6000000001408151471`), blocking `spouse_root_id` (`6000000008176366845`, Smārta),
/// Vidya's spouse (`Ravi Mallikarjunaiah`, non-brāhmaṇa), and `capped_branch_hop.is_some()`.
pub fn build_hebbar_clan_index(gen: &GeniGenealogy) -> HebbarClanIndex {
    let mut adj: HashMap<&str, Vec<&str>> = HashMap::new();
    for (pid, p) in &gen.people {
        for nb in p
            .parents
            .iter()
            .chain(&p.children)
            .chain(&p.siblings)
            .chain(&p.spouses)
        {
            if gen.people.contains_key(nb) {
                adj.entry(pid.as_str()).or_default().push(nb.as_str());
                adj.entry(nb.as_str()).or_default().push(pid.as_str());
            }
        }
    }

    let mut blocked: HashSet<&str> = HashSet::new();
    if let Some(sp) = gen.spouse_root_id.as_deref() {
        blocked.insert(sp);
    }
    blocked.insert("6000000008176366845");
    blocked.insert("6000000012581896354");
    if let Some(vidya) = gen.people.get("6000000001408151485") {
        for sp in &vidya.spouses {
            blocked.insert(sp.as_str());
        }
    }
    for (pid, p) in &gen.people {
        if p.capped_branch_hop.is_some() {
            blocked.insert(pid.as_str());
        }
    }

    let mut ids: HashSet<String> = HashSet::new();
    let mut q: VecDeque<&str> = VecDeque::new();
    if gen.people.contains_key(&gen.root_id) && !blocked.contains(gen.root_id.as_str()) {
        ids.insert(gen.root_id.clone());
        q.push_back(gen.root_id.as_str());
    }
    while let Some(u) = q.pop_front() {
        if let Some(nbs) = adj.get(u) {
            for &v in nbs {
                if !blocked.contains(v) && ids.insert(v.to_string()) {
                    q.push_back(v);
                }
            }
        }
    }

    let mut idx = HebbarClanIndex {
        ids,
        root_id: gen.root_id.clone(),
        candidates: Vec::new(),
        by_token: HashMap::new(),
        rel_candidates: Vec::new(),
        all_people_names: gen
            .people
            .iter()
            .map(|(k, v)| (k.clone(), v.name.clone()))
            .collect(),
    };
    let stop: HashSet<&str> = COMMON_STOP_TOKENS.iter().copied().collect();
    let distinct: HashSet<&str> = HEBBAR_DISTINCTIVE_TOKENS.iter().copied().collect();

    for (pid, p) in &gen.people {
        if let Some(ref rtr) = p.rel_to_root {
            if !p.name.contains("<private>") {
                let mut norms = Vec::new();
                for part in p
                    .name
                    .split(|c: char| !c.is_alphanumeric())
                    .filter(|s| s.len() >= 3)
                {
                    let n = normalize_indic_token(part);
                    if n.len() >= 3 {
                        norms.push(n);
                    }
                }
                idx.rel_candidates.push(RelCandidate {
                    id: pid.clone(),
                    name: p.name.clone(),
                    rel_to_root: rtr.to_lowercase(),
                    fam_text: p
                        .immediate_family_text
                        .as_deref()
                        .unwrap_or("")
                        .to_lowercase(),
                    norms,
                });
            }
        }
    }

    for pid in &idx.ids {
        let Some(p) = gen.people.get(pid) else {
            continue;
        };
        let clean_name = p.name.replace("<private>", "");
        let toks: HashSet<String> = ascii_alpha_tokens(&clean_name).into_iter().collect();
        if toks.is_empty() {
            continue;
        }
        let has_hebbar_marker = toks
            .iter()
            .any(|t| distinct.contains(t.as_str()) || t == "hebbar");
        let birth_year = p
            .birth_year
            .as_deref()
            .and_then(|s| s.trim().parse::<i32>().ok());
        let c_idx = idx.candidates.len();
        for t in &toks {
            if !stop.contains(t.as_str()) {
                idx.by_token.entry(t.clone()).or_default().push(c_idx);
            }
        }
        idx.candidates.push(GeniCandidate {
            id: pid.clone(),
            name: p.name.clone(),
            tokens: toks,
            rel_to_root: p.rel_to_root.clone(),
            has_hebbar_marker,
            deceased: p.deceased,
            birth_year,
        });
    }

    idx
}

impl HebbarClanIndex {
    pub fn match_profile(
        &self,
        explicit_geni_id: Option<&str>,
        body_geni_ids: &[String],
        candidate_names: &[String],
    ) -> Option<GeniHebbarMatch> {
        if let Some(gid) = explicit_geni_id {
            if self.ids.contains(gid) {
                let cand = self.candidates.iter().find(|c| c.id == gid);
                return Some(GeniHebbarMatch {
                    geni_id: gid.to_string(),
                    geni_name: cand.map(|c| c.name.clone()).unwrap_or_default(),
                    rel_to_root: cand.and_then(|c| c.rel_to_root.clone()),
                    matched_by: "geni_id".to_string(),
                });
            }
        }
        for gid in body_geni_ids {
            if self.ids.contains(gid) {
                let cand = self.candidates.iter().find(|c| c.id == *gid);
                return Some(GeniHebbarMatch {
                    geni_id: gid.clone(),
                    geni_name: cand.map(|c| c.name.clone()).unwrap_or_default(),
                    rel_to_root: cand.and_then(|c| c.rel_to_root.clone()),
                    matched_by: "geni_body_id".to_string(),
                });
            }
        }

        let stop: HashSet<&str> = COMMON_STOP_TOKENS.iter().copied().collect();
        let distinct: HashSet<&str> = HEBBAR_DISTINCTIVE_TOKENS.iter().copied().collect();

        let mut best: Option<(u8, u8, usize, &GeniCandidate)> = None;
        for cname in candidate_names {
            let ctoks: HashSet<String> = ascii_alpha_tokens(cname).into_iter().collect();
            if ctoks.len() < 2 {
                continue;
            }
            let mut hit_counts: HashMap<usize, usize> = HashMap::new();
            for t in &ctoks {
                if stop.contains(t.as_str()) {
                    continue;
                }
                if let Some(list) = self.by_token.get(t) {
                    for &ci in list {
                        *hit_counts.entry(ci).or_insert(0) += 1;
                    }
                }
            }
            let mut cand_indices: Vec<usize> = hit_counts.keys().copied().collect();
            cand_indices.sort_unstable();
            for ci in cand_indices {
                let cand = &self.candidates[ci];
                if cand.deceased || cand.birth_year.is_some_and(|y| y < 1925) {
                    continue;
                }
                let inter: Vec<&String> = ctoks.intersection(&cand.tokens).collect();
                if inter.len() < 2 {
                    continue;
                }
                let non_stop = inter.iter().any(|t| !stop.contains(t.as_str()));
                if !non_stop {
                    continue;
                }
                let has_distinct = inter.iter().any(|t| distinct.contains(t.as_str()));
                let has_non_village_given = inter
                    .iter()
                    .any(|t| !stop.contains(t.as_str()) && !distinct.contains(t.as_str()) && t.as_str() != "hassan");
                let has_rel = cand.rel_to_root.is_some() && inter.len() >= 2;
                let full_subset = cand.tokens.len() >= 2
                    && cand.tokens.is_subset(&ctoks)
                    && cand.has_hebbar_marker
                    && has_non_village_given;
                if (has_distinct && has_non_village_given)
                    || (has_rel && cand.has_hebbar_marker)
                    || full_subset
                {
                    let sc = (
                        u8::from(cand.rel_to_root.is_some()),
                        u8::from(!cand.name.contains("<private>")),
                        inter.len(),
                        cand,
                    );
                    if best.as_ref().map(|b| (sc.0, sc.1, sc.2) > (b.0, b.1, b.2)).unwrap_or(true) {
                        best = Some(sc);
                    }
                }
            }
        }
        best.map(|(_, _, _, cand)| GeniHebbarMatch {
            geni_id: cand.id.clone(),
            geni_name: cand.name.clone(),
            rel_to_root: cand.rel_to_root.clone(),
            matched_by: "geni_name".to_string(),
        })
    }

    /// Match a file inside a close-family subdir (`rangarAja-parivAraH/`, `deshikAchArya-parivAraH/`,
    /// `vishvanAtha-parivAraH/`, `mallikArjuna-parivAraH/`) against `rel_to_root` profiles.
    pub fn match_family_subdir(
        &self,
        rel_path: &str,
        title: &str,
        other_names: &[String],
        google_names: &[String],
    ) -> Option<GeniHebbarMatch> {
        let in_family = rel_path.starts_with("rangarAja-parivAraH/")
            || rel_path.starts_with("deshikAchArya-parivAraH/")
            || rel_path.starts_with("vishvanAtha-parivAraH/")
            || rel_path.starts_with("mallikArjuna-parivAraH/");
        if !in_family
            || rel_path.ends_with("shrIvatsajAmAtA-vijayaH.md")
            || rel_path.ends_with("chinmayI-mAtA-rAgiNI.md")
        {
            return None;
        }

        // Derive branch & role hints from rel_path
        let branch_hints: Vec<&str> = if rel_path.contains("harIsha-parivAraH/") {
            vec!["hareesh", "kadaba"]
        } else if rel_path.contains("prasAda-parivAraH/") {
            vec!["prasad", "kadaba"]
        } else if rel_path.contains("ramesha-parivAraH/") {
            vec!["ramesh", "kadaba"]
        } else if rel_path.contains("sheShAdri-parivAraH/") {
            vec!["seshadri", "setlur"]
        } else if rel_path.contains("shrIvatsa-parivAraH/") {
            vec!["srivatsan", "kadaba"]
        } else if rel_path.contains("vishvAsa-parivAraH/") {
            vec!["vishvas", "vaishvaasi", "shruthi"]
        } else if rel_path.contains("vAsuki-parivAraH/") {
            vec!["vasuki", "kadaba"]
        } else if rel_path.contains("shyAma-parivAraH/") {
            vec!["shamsundar"]
        } else if rel_path.contains("rAghava-parivAraH/") {
            vec!["vasuki", "champakamala"]
        } else if rel_path.contains("vAsuki_mAtula-parivAraH/") {
            vec!["narasimha", "champakamala", "vasuki"]
        } else if rel_path.contains("narasiMha-parivAraH/") {
            vec!["deshikachar", "narasimha"]
        } else if rel_path.starts_with("vishvanAtha-parivAraH/") {
            vec!["viswanath", "shruthi"]
        } else if rel_path.starts_with("mallikArjuna-parivAraH/") {
            vec!["mallikarjuniah", "vidya", "ravi"]
        } else {
            return None;
        };

        let mut stem_norms: Vec<String> = Vec::new();
        let clean_title = title.split('(').next().unwrap_or(title).trim();
        let tail = clean_title.rsplit('-').next().unwrap_or(clean_title).trim();
        for raw in [tail, clean_title]
            .into_iter()
            .chain(other_names.iter().map(|s| s.as_str()))
            .chain(google_names.iter().map(|s| s.as_str()))
        {
            for tok in raw
                .split(|c: char| !c.is_alphanumeric() && !('\u{0900}'..='\u{097F}').contains(&c))
                .filter(|s| !s.is_empty())
            {
                let lc = tok.to_lowercase();
                if lc.contains("patn")
                    || lc.contains("पत्नी")
                    || lc.contains("suta")
                    || lc.contains("putr")
                {
                    continue;
                }
                let stripped = tok
                    .trim_end_matches('ः')
                    .trim_end_matches("Arya")
                    .trim_end_matches("ar");
                let iast = sanscript::transliterate(
                    stripped,
                    sanscript::Scheme::Devanagari,
                    sanscript::Scheme::Iast,
                );
                let n = normalize_indic_token(&iast);
                if n.len() >= 4
                    && !matches!(
                        n.as_str(),
                        "pitr" | "pitrvya" | "matul" | "patn" | "putr" | "bhrat" | "kadab"
                    )
                {
                    stem_norms.push(n);
                }
            }
        }
        if stem_norms.is_empty() {
            return None;
        }

        // Role-specific direct disambiguation for close family
        let role_hint: Option<&str> = if rel_path.ends_with("vishvAsaH.md") {
            Some("yourself")
        } else if rel_path.ends_with("shrutiH.md") {
            Some("your wife")
        } else if rel_path.ends_with("pitR-vAsukiH.md") {
            Some("your father")
        } else if rel_path.ends_with("nAgaratnA.md") {
            Some("your mother")
        } else if rel_path.ends_with("vidyA.md") {
            Some("your sister")
        } else if rel_path.ends_with("narasiMhAyyangAryaH.md") {
            Some("your grandfather")
        } else if rel_path.ends_with("vishvanAthaH.md") {
            Some("your father-in-law")
        } else if rel_path.ends_with("jAnakI.md") {
            Some("your mother-in-law")
        } else if rel_path.ends_with("shrIrAmaH.md") || rel_path.ends_with("raviH.md") {
            Some("your brother-in-law")
        } else if rel_path.ends_with("supratyayaH.md") || rel_path.ends_with("vajrayudhmaH.md") {
            Some("your son")
        } else if rel_path.ends_with("mAtula-vAsukiH.md")
            || rel_path.contains("pitRvya-")
            || rel_path.ends_with("shyAmasundaraH.md")
        {
            Some("your uncle")
        } else if rel_path.ends_with("champakamAlA.md") || rel_path.contains("patnI-") {
            Some("your aunt")
        } else {
            None
        };

        let mut scored: Vec<(u8, usize, &RelCandidate)> = Vec::new();
        for rc in &self.rel_candidates {
            if let Some(rh) = role_hint {
                if rc.rel_to_root != rh {
                    continue;
                }
            }
            let branch_ok = branch_hints
                .iter()
                .any(|b| rc.fam_text.contains(b) || rc.name.to_lowercase().contains(b));
            if !branch_ok {
                continue;
            }
            let mut matched_stems = 0usize;
            for sn in &stem_norms {
                if rc.norms.iter().any(|rn| {
                    rn == sn || (role_hint.is_some() && (rn.starts_with(sn) || sn.starts_with(rn)))
                }) {
                    matched_stems += 1;
                }
            }
            if matched_stems > 0 {
                let exact_role = u8::from(role_hint.is_some());
                scored.push((exact_role, matched_stems, rc));
            }
        }
        scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
        scored.first().map(|(_, _, rc)| GeniHebbarMatch {
            geni_id: rc.id.clone(),
            geni_name: rc.name.clone(),
            rel_to_root: Some(rc.rel_to_root.clone()),
            matched_by: "family_subdir".to_string(),
        })
    }
}

pub fn load_wa_denom_groups(dump_dir: &Path) -> Result<HashMap<String, HashSet<WaDenomGroup>>, String> {
    let msg_path = dump_dir.join("msgstore.db");
    if !msg_path.is_file() {
        return Ok(HashMap::new());
    }
    let wa_path = dump_dir.join("wa.db");
    run_sync(async {
        let mcon = open_ro(&msg_path).await?;
        let wcon = if wa_path.is_file() {
            Some(open_ro(&wa_path).await?)
        } else {
            None
        };
        let lookup = load_db_lookup(&mcon, wcon.as_ref()).await?;

        let mut target_groups: Vec<(i64, i64, WaDenomGroup)> = Vec::new();
        let mut rows = mcon
            .query(
                "SELECT c._id, c.jid_row_id, COALESCE(c.subject, '') \
                 FROM chat c JOIN jid j ON c.jid_row_id = j._id \
                 WHERE j.raw_string LIKE '%@g.us'",
                (),
            )
            .await
            .map_err(|e| e.to_string())?;
        while let Some(row) = rows.next().await.map_err(|e| e.to_string())? {
            let cid: i64 = row.get(0).map_err(|e| e.to_string())?;
            let jid_row_id: i64 = row.get(1).map_err(|e| e.to_string())?;
            let subj: String = row.get(2).map_err(|e| e.to_string())?;
            let sl = subj.to_lowercase();
            let tag = if sl.contains("rangasvami_prajah") || subj.contains("रङ्गस्वामि-प्रजाः") {
                Some(WaDenomGroup::HebbarClan)
            } else if sl.contains("iyengars only") {
                Some(WaDenomGroup::Iyengar)
            } else if sl.contains("deshika vadak") || subj.contains("देशिकपक्षः") {
                Some(WaDenomGroup::Vadakalai)
            } else if subj.contains("श्रीवैष्णवसभा")
                || sl.contains("srivaishnava vigrahams")
                || sl.contains("srivaishnava retreat")
                || sl.contains("ramanujacharya darshan")
            {
                Some(WaDenomGroup::Srivaishnava)
            } else if subj.contains("अद्वैतसभा") || sl.contains("advaitasabh") {
                Some(WaDenomGroup::Smarta)
            } else {
                None
            };
            if let Some(t) = tag {
                target_groups.push((cid, jid_row_id, t));
            }
        }

        let mut out: HashMap<String, HashSet<WaDenomGroup>> = HashMap::new();
        for (cid, gjid_row_id, tag) in target_groups {
            let mut uids: Vec<i64> = Vec::new();
            if let Ok(mut srows) = mcon
                .query(
                    "SELECT DISTINCT sender_jid_row_id FROM message \
                     WHERE chat_row_id = ?1 AND from_me = 0 AND sender_jid_row_id IS NOT NULL",
                    libsql::params![cid],
                )
                .await
            {
                while let Ok(Some(r)) = srows.next().await {
                    if let Ok(u) = r.get::<i64>(0) {
                        uids.push(u);
                    }
                }
            }
            if let Ok(mut prows) = mcon
                .query(
                    "SELECT user_jid_row_id FROM group_participant_user WHERE group_jid_row_id = ?1",
                    libsql::params![gjid_row_id],
                )
                .await
            {
                while let Ok(Some(r)) = prows.next().await {
                    if let Ok(u) = r.get::<i64>(0) {
                        uids.push(u);
                    }
                }
            }
            for uid in uids {
                if let Some(raw) = lookup.jid_by_id.get(&uid) {
                    let (_pn, pk, _, _) = resolve_jid_details(&lookup, raw);
                    if pk.len() == 10 {
                        out.entry(pk).or_default().insert(tag);
                    }
                }
            }
        }
        Ok(out)
    })
}

fn extract_str_array(fm: &str, key: &str) -> Vec<String> {
    let Ok(val) = toml::from_str::<toml::Value>(fm) else {
        return vec![];
    };
    val.get(key)
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default()
}

fn extract_str(fm: &str, key: &str) -> Option<String> {
    let Ok(val) = toml::from_str::<toml::Value>(fm) else {
        return None;
    };
    val.get(key).and_then(|v| v.as_str()).map(|s| s.to_string())
}

fn body_geni_ids(body: &str) -> Vec<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"Geni[^\n\[]*\[(\d{8,22})\]").unwrap());
    re.captures_iter(body).map(|c| c[1].to_string()).collect()
}

fn fold_iast(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            'ā' | 'Ā' => out.push('a'),
            'ī' | 'Ī' => out.push('i'),
            'ū' | 'Ū' => out.push('u'),
            'ṛ' | 'Ṛ' | 'ṝ' | 'Ṝ' => out.push('r'),
            'ḷ' | 'Ḷ' => out.push('l'),
            'ś' | 'Ś' | 'ṣ' | 'Ṣ' => out.push('s'),
            'ṇ' | 'Ṇ' | 'ñ' | 'Ñ' | 'ṅ' | 'Ṅ' => out.push('n'),
            'ṭ' | 'Ṭ' => out.push('t'),
            'ḍ' | 'Ḍ' => out.push('d'),
            'ḥ' | 'Ḥ' | 'ṃ' | 'Ṃ' => out.push('m'),
            c => out.push(c),
        }
    }
    out
}

/// Build profile-identity text from headers, Baseline Profile, Google Contacts Notes,
/// Profile & Background, and Relationship Assessment (skipping raw chat snippet quotes).
fn build_identity_text(
    title: &str,
    other_names: &[String],
    google_names: &[String],
    groups: &[String],
    raw_body: &str,
) -> (String, String) {
    let mut header_parts = Vec::new();
    header_parts.push(title.to_string());
    header_parts.extend(other_names.iter().cloned());
    header_parts.extend(google_names.iter().cloned());
    header_parts.extend(groups.iter().cloned());

    let mut body_clean_lines = Vec::new();
    let mut in_profile_section = false;
    for line in raw_body.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("## Baseline Profile")
            || trimmed.starts_with("## Google Contacts")
            || trimmed.starts_with("### Google Contacts Notes")
            || trimmed.starts_with("## Profile & Background")
            || trimmed.starts_with("## Relationship Assessment")
        {
            in_profile_section = true;
            continue;
        }
        if trimmed.starts_with("## Logged Evidence") || trimmed.starts_with("## Boundaries") {
            in_profile_section = false;
            continue;
        }
        if trimmed.to_lowercase().contains("neighbor") {
            continue;
        }
        if in_profile_section {
            if !trimmed.is_empty() {
                body_clean_lines.push(trimmed.to_string());
            }
        } else if !trimmed.is_empty()
            && !trimmed.contains("[WA ")
            && !trimmed.contains("[TG ")
            && !trimmed.contains(" ME]")
            && !trimmed.contains(" P]")
        {
            body_clean_lines.push(trimmed.to_string());
        }
    }

    (
        fold_iast(&header_parts.join(" | ")),
        fold_iast(&body_clean_lines.join("\n")),
    )
}

fn re_non_hebbar_explicit() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)(\bjain\b|जैन|\bmAdhva|\bmadhva|माध्व|मध्व|pUrNaprajna|uttarAdi|pejAvara|pUrNabodha|\bsmArta|\bsmarta|स्मार्त|nambUtiri|namboodiri|नम्बूतिरि|havyaka|हव्यक|hegaDe|hegde|हॆगडे|sanketi|सङ्केति|maTTUru|मत्तूरु|hoysaLa|होय्सळ|chitpavan|deshastha|karhade|\biyer\b|अय्यर्|kAshmIra|kashmiri|gauDIya|गौडीय|puShTimArga|पुष्टिमार्ग|Arya.?samAj|आर्य.?समाज|\bchristian\b|\bmuslim\b|gauDa|गौडः|\breddy\b|kODava|कॊडव|vaikhAnasa|वैखानस|parakAla|परकाल|ahobila|अहोबिल|ANDavan|आण्डवन्|tenkalai|tengalai|maNDyam|मण्ड्यम्)",
        )
        .unwrap()
    })
}

pub fn classify_profile_denomination(
    rel_path: &str,
    title: &str,
    other_names: &[String],
    google_names: &[String],
    groups: &[String],
    raw_body: &str,
    wa_groups: &HashSet<WaDenomGroup>,
    geni_match: Option<&GeniHebbarMatch>,
) -> Option<(String, String)> {
    // 1. Lineage directory rules (highest certainty)
    if rel_path == "rangarAja-parivAraH/vAsuki-parivAraH/vishvAsa-parivAraH/shrutiH.md"
        || rel_path.starts_with("vishvanAtha-parivAraH/")
    {
        return Some(("Smārta".into(), "lineage-dir".into()));
    }
    if rel_path == "rangarAja-parivAraH/shrIvatsa-parivAraH/shrIvatsajAmAtA-vijayaH.md"
        || rel_path == "deshikAchArya-parivAraH/narasiMha-parivAraH/vAsuki_mAtula-parivAraH/rAghava-parivAraH/chinmayI-mAtA-rAgiNI.md"
    {
        // In-laws whose origin is not inferred from marital dir alone
    } else if rel_path.starts_with("rangarAja-parivAraH/")
        || rel_path.starts_with("deshikAchArya-parivAraH/")
        || rel_path == "mallikArjuna-parivAraH/ravi-parivAraH/vidyA.md"
    {
        return Some(("Hebbar Śrīvaiṣṇava".into(), "lineage-dir".into()));
    }
    if rel_path.starts_with("mallikArjuna-parivAraH/") {
        return Some(("Non-Brāhmaṇa".into(), "lineage-dir".into()));
    }
    if rel_path.starts_with("maTTUru-vaidikAH/") {
        return Some(("Smārta (Sanketi)".into(), "lineage-dir".into()));
    }
    if rel_path.starts_with("pradIpasimha-parivAraH/") {
        return Some(("Mādhva".into(), "lineage-dir".into()));
    }
    if rel_path.starts_with("gauDa-ravi-parivAraH/") {
        return Some(("Vokkaliga (Gauḍa)".into(), "lineage-dir".into()));
    }
    if rel_path.starts_with("mohita-parivAraH/") {
        return Some(("Vaidika Brāhmaṇa (Mādhyandina)".into(), "lineage-dir".into()));
    }

    let (header_txt, body_clean) =
        build_identity_text(title, other_names, google_names, groups, raw_body);
    let combined = format!("{header_txt}\n{body_clean}");

    // 2. Explicit non-Hindu / distinct Hindu-reform / non-Brāhmaṇa traditions
    static JAIN_RE: OnceLock<Regex> = OnceLock::new();
    if JAIN_RE
        .get_or_init(|| Regex::new(r"(?i)(\bjain\b|jaina|जैन)").unwrap())
        .is_match(&header_txt)
    {
        return Some(("Jain".into(), "header-text".into()));
    }
    static ARYA_RE: OnceLock<Regex> = OnceLock::new();
    if ARYA_RE
        .get_or_init(|| Regex::new(r"(?i)(Arya.?samAj|आर्य.?समाज)").unwrap())
        .is_match(&combined)
    {
        return Some(("Ārya Samāja".into(), "profile-text".into()));
    }
    static MUSLIM_RE: OnceLock<Regex> = OnceLock::new();
    if MUSLIM_RE
        .get_or_init(|| {
            Regex::new(r"(?i)(\bmuslim\b|suhaila.?ahamad|\b(muhammad|mohammed|mohammad|ahmed|ahmad|khan|shaikh|sheikh|imran|irfan|salman|tariq|farooq|faisal|nadeem|wasim|yusuf|abdul|ansari|qureshi|syed|rizwan|zafar|shabbir|azhar|rafiq|kareem|rahman|hussain|aslam|javed|zubair|sohail|nizam|sadiq|latif|mustafa|akbar|ishaq|usman|ibrahim|ismail|khalid)\b)").unwrap()
        })
        .is_match(&header_txt)
    {
        return Some(("Muslim".into(), "header-text".into()));
    }
    static CHRIS_RE: OnceLock<Regex> = OnceLock::new();
    if CHRIS_RE
        .get_or_init(|| {
            Regex::new(r"(?i)(\bchristian\b|\bpastor\b|\bchurch\b|\bjesuit\b|\bfernandez\b)").unwrap()
        })
        .is_match(&header_txt)
    {
        return Some(("Christian".into(), "header-text".into()));
    }
    static SAKTA_RE: OnceLock<Regex> = OnceLock::new();
    if SAKTA_RE
        .get_or_init(|| Regex::new(r"(?i)(\bsakta|shAkta|शाक्त)").unwrap())
        .is_match(&combined)
    {
        return Some(("Śākta".into(), "profile-text".into()));
    }
    static GAUDIYA_RE: OnceLock<Regex> = OnceLock::new();
    if GAUDIYA_RE
        .get_or_init(|| Regex::new(r"(?i)(gauDIya|गौडीय|\biskcon\b)").unwrap())
        .is_match(&header_txt)
        || Regex::new(r"(?i)(gauDIya|गौडीय)")
            .unwrap()
            .is_match(&combined)
    {
        return Some(("Gauḍīya Vaiṣṇava".into(), "profile-text".into()));
    }
    static PUSHTI_RE: OnceLock<Regex> = OnceLock::new();
    if PUSHTI_RE
        .get_or_init(|| Regex::new(r"(?i)(puShTimArga|पुष्टिमार्ग)").unwrap())
        .is_match(&combined)
    {
        return Some(("Puṣṭimārga Vaiṣṇava".into(), "profile-text".into()));
    }
    static RAJPUT_RE: OnceLock<Regex> = OnceLock::new();
    if RAJPUT_RE
        .get_or_init(|| Regex::new(r"(?i)(rAThoDa|rathore|राठोड)").unwrap())
        .is_match(&header_txt)
    {
        return Some(("Kṣatriya (Mādhyandina)".into(), "header-text".into()));
    }

    // 3. Hebbar Śrīvaiṣṇava (clansfolk) — explicit Hebbar markers, WhatsApp Rangasvami_prajah, or verified Geni match
    static HEBBAR_EXPLICIT_RE: OnceLock<Regex> = OnceLock::new();
    let hebbar_text_hit = HEBBAR_EXPLICIT_RE
        .get_or_init(|| {
            Regex::new(
                r"(?i)(hebb[aA]r.?sabh[aA]|हॆब्बार्|हेब्बार|ಹೆಬ್ಬಾರ್|hebbar.?(?:iyengar|srivaisnava|srivaish|shrIvaiSh)|अत्तावर|attAvara|काडब|k[aA]Daba|सेत्लूर्|seTlUr|गोरूरु|gOrUr|नॊणविनकॆरॆ|nonavinakere|शान्तिग्राम|shAntigrAma|(?:अम्बुग|ambuga).*(?:देशिक|दॊरै|श्रीहरि|deshik|dOrai|shrIhari)|(?:देशिक|दॊरै|श्रीहरि|deshik|dOrai|shrIhari).*(?:अम्बुग|ambuga)|rangasvAmi.*praj|पृथ्वीराजो.?मातुल)",
            )
            .unwrap()
        })
        .is_match(&combined);

    let is_hebbar_wa = wa_groups.contains(&WaDenomGroup::HebbarClan);
    let non_hebbar_override = re_non_hebbar_explicit().is_match(&header_txt)
        || Regex::new(r"(?i)(Bengaluru Telugu|Aṣṭagrāma|Astagrama|Sanketi dialects|Koothapakkam|kUthapAkkam|कूतपाक्क)")
            .unwrap()
            .is_match(&combined);

    // Specific Hebbar sub-cases (e.g. Ambuga Āṇḍavan, Parakāla Hebbar) still carry "Hebbar Śrīvaiṣṇava"
    if hebbar_text_hit || is_hebbar_wa {
        return Some((
            "Hebbar Śrīvaiṣṇava".into(),
            if is_hebbar_wa {
                "wa-hebbar-clan".into()
            } else {
                "hebbar-text".into()
            },
        ));
    }
    if let Some(gm) = geni_match {
        if !non_hebbar_override {
            return Some((
                "Hebbar Śrīvaiṣṇava".into(),
                format!("geni:{}({})", gm.matched_by, gm.geni_id),
            ));
        }
    }

    // 4. Other Śrīvaiṣṇava sub-denominations
    static VAIKHANASA_RE: OnceLock<Regex> = OnceLock::new();
    if VAIKHANASA_RE
        .get_or_init(|| Regex::new(r"(?i)(vaikhAnasa|वैखानस)").unwrap())
        .is_match(&combined)
    {
        return Some(("Śrīvaiṣṇava (Vaikhānasa)".into(), "profile-text".into()));
    }
    static PARAKALA_RE: OnceLock<Regex> = OnceLock::new();
    if PARAKALA_RE
        .get_or_init(|| Regex::new(r"(?i)(parakAla|परकाल)").unwrap())
        .is_match(&combined)
    {
        return Some(("Śrīvaiṣṇava (Parakāla Maṭha)".into(), "profile-text".into()));
    }
    static AHOBILA_RE: OnceLock<Regex> = OnceLock::new();
    if AHOBILA_RE
        .get_or_init(|| Regex::new(r"(?i)(ahobila|अहोबिल)").unwrap())
        .is_match(&combined)
    {
        return Some(("Śrīvaiṣṇava (Ahobila Maṭha)".into(), "profile-text".into()));
    }
    static ANDAVAN_RE: OnceLock<Regex> = OnceLock::new();
    if ANDAVAN_RE
        .get_or_init(|| Regex::new(r"(?i)(ANDavan|आण्डवन्)").unwrap())
        .is_match(&combined)
    {
        return Some(("Śrīvaiṣṇava (Āṇḍavan)".into(), "profile-text".into()));
    }
    static MANDYAM_RE: OnceLock<Regex> = OnceLock::new();
    if MANDYAM_RE
        .get_or_init(|| Regex::new(r"(?i)(maNDaya|maNDyam|mandyam|मण्ड्यम्)").unwrap())
        .is_match(&combined)
    {
        return Some(("Śrīvaiṣṇava (Mandyam)".into(), "profile-text".into()));
    }
    static TENKALAI_RE: OnceLock<Regex> = OnceLock::new();
    if TENKALAI_RE
        .get_or_init(|| Regex::new(r"(?i)(tenkalai|tengalai|तॆङ्कलै|लोकाचार्यसम्प्रदाय)").unwrap())
        .is_match(&combined)
    {
        return Some(("Śrīvaiṣṇava (Teṅkalai)".into(), "profile-text".into()));
    }
    static VADAKALAI_RE: OnceLock<Regex> = OnceLock::new();
    if VADAKALAI_RE
        .get_or_init(|| Regex::new(r"(?i)(vaDakalai|vadakalai|वडकलै|कोटिकन्यादान|तताचार्य|tAtAchArya|tatacarya|kUthapAkkam|koothapakkam|navalpakkam|नवलपाक्क|कूतपाक्क)").unwrap())
        .is_match(&combined)
    {
        return Some(("Śrīvaiṣṇava (Vaḍakalai)".into(), "profile-text".into()));
    }

    // 5. Mādhva (before generic WA:Srivaishnava or Smārta in case a Mādhva is in a Sanskrit/BrahmaSutra group)
    static MADHVA_RE: OnceLock<Regex> = OnceLock::new();
    if MADHVA_RE
        .get_or_init(|| {
            Regex::new(r"(?i)(\bmAdhva|\bmadhva|माध्व|मध्व|pUrNaprajna|पूर्णप्रज्ञ|pUrNabodha|पूर्णबोध|nyAyasudhA|न्यायसुधा|uttarAdi|उत्तरादि|pejAvara|पेजावर|rAghavendra.?maTha|राघवेन्द्र.?मठ|sumadhva)").unwrap()
        })
        .is_match(&combined)
    {
        return Some(("Mādhva".into(), "profile-text".into()));
    }

    // 6. Explicit Śrīvaiṣṇava / Iyengar text or WhatsApp Śrīvaiṣṇava/Iyengar groups
    static SRIV_RE: OnceLock<Regex> = OnceLock::new();
    if SRIV_RE
        .get_or_init(|| {
            Regex::new(r"(?i)(shrIvaiShNava|srivaishnava|srivaisnava|श्रीवैष्णव|\biyengar\b|ayyangar|आय्यङ्गार|अय्यङ्गार्|paLaveri|पऴवेरि)").unwrap()
        })
        .is_match(&combined)
    {
        return Some(("Śrīvaiṣṇava".into(), "profile-text".into()));
    }

    // 7. Smārta & sub-traditions
    static SANKETI_RE: OnceLock<Regex> = OnceLock::new();
    if SANKETI_RE
        .get_or_init(|| Regex::new(r"(?i)(sanketi|सङ्केति|maTTUru|mattur|मत्तूरु)").unwrap())
        .is_match(&header_txt)
    {
        return Some(("Smārta (Sanketi)".into(), "header-text".into()));
    }
    static HAVYAKA_RE: OnceLock<Regex> = OnceLock::new();
    if HAVYAKA_RE
        .get_or_init(|| Regex::new(r"(?i)(havyaka|हव्यक|hegaDe|hegde|हॆगडे)").unwrap())
        .is_match(&header_txt)
    {
        return Some(("Smārta (Havyaka)".into(), "header-text".into()));
    }
    static NAMBU_RE: OnceLock<Regex> = OnceLock::new();
    if NAMBU_RE
        .get_or_init(|| Regex::new(r"(?i)(nambUtiri|namboodiri|नम्बूतिरि)").unwrap())
        .is_match(&combined)
    {
        return Some(("Smārta (Nambūdiri)".into(), "profile-text".into()));
    }
    static KASHMIR_RE: OnceLock<Regex> = OnceLock::new();
    if KASHMIR_RE
        .get_or_init(|| Regex::new(r"(?i)(kAshmIraka|kashmiri.?pandit|काश्मीर)").unwrap())
        .is_match(&header_txt)
    {
        return Some(("Smārta (Kāśmīra)".into(), "header-text".into()));
    }
    static KAR_SMARTA_RE: OnceLock<Regex> = OnceLock::new();
    if KAR_SMARTA_RE
        .get_or_init(|| Regex::new(r"(?i)(hoysaLa|होय्सळ|baDaganADu|बडगनाडु)").unwrap())
        .is_match(&header_txt)
    {
        return Some(("Smārta (Karṇāṭaka)".into(), "header-text".into()));
    }
    static MAH_SMARTA_RE: OnceLock<Regex> = OnceLock::new();
    if MAH_SMARTA_RE
        .get_or_init(|| {
            Regex::new(r"(?i)(chitpavan|deshastha|karhade|joglekar|जोगळेकर|gokhale|गोखले|kelkar|कॆळकर्|kulakarNI|कुलकर्णी)").unwrap()
        })
        .is_match(&header_txt)
    {
        return Some(("Smārta (Mahārāṣṭra)".into(), "header-text".into()));
    }
    static IYER_RE: OnceLock<Regex> = OnceLock::new();
    if IYER_RE
        .get_or_init(|| Regex::new(r"(?i)(\biyer\b|अय्यर्)").unwrap())
        .is_match(&header_txt)
    {
        return Some(("Smārta (Iyer)".into(), "header-text".into()));
    }
    static SMARTA_RE: OnceLock<Regex> = OnceLock::new();
    if SMARTA_RE
        .get_or_init(|| {
            Regex::new(r"(?i)(\bsmArta|\bsmarta|स्मार्त|shRngeri|शृङ्गेरी|advaita.?yoga|advaita.?sabhA|\bsaankarite|kanci.?matha|kanci.?parampara|\badvaita\b)").unwrap()
        })
        .is_match(&combined)
    {
        return Some(("Smārta".into(), "profile-text".into()));
    }

    // 8. WhatsApp denomination group fallback (when profile text gave no explicit sampradāya)
    if wa_groups.contains(&WaDenomGroup::Vadakalai) {
        return Some(("Śrīvaiṣṇava (Vaḍakalai)".into(), "wa-deshika-vadak".into()));
    }
    if wa_groups.contains(&WaDenomGroup::Iyengar) {
        return Some(("Śrīvaiṣṇava (Iyengar)".into(), "wa-iyengars-only".into()));
    }
    if wa_groups.contains(&WaDenomGroup::Srivaishnava) {
        return Some(("Śrīvaiṣṇava".into(), "wa-srivaishnava-grp".into()));
    }
    if wa_groups.contains(&WaDenomGroup::Smarta)
        && !Regex::new(r"(?i)(shinde|शिन्दे|\bdAsa\b|\bdas\b|राकेशदास)")
            .unwrap()
            .is_match(&header_txt)
    {
        return Some(("Smārta".into(), "wa-advaita-sabha".into()));
    }

    // 9. Vaidika / Brāhmaṇa indicators (śākhā, gotra, vedic priest, brāhmaṇa surname in header)
    static VAIDIKA_RE: OnceLock<Regex> = OnceLock::new();
    if VAIDIKA_RE
        .get_or_init(|| {
            Regex::new(r"(?i)(mAdhyandina|माध्यन्दिन|kANva|काण्व|shAkala|शाकल|taittirIya|तैत्तिरीय|sAmavedI|सामवेदी|chandoga|छन्दोग|avadhaan|avadhAnI|अवधानी|shrautI|श्रौती|agnihotrI|अग्निहोत्री|purohita|पुरोहित|bhAradvAja|भारद्वाज|kauNDinyAyana|कौण्डिन्यायन|vAsiShTha|वासिष्ठ|shANDilya|शाण्डिल्य|\bmishra\b|मिश्र|sharmA|शर्मा|shAstrI|शास्त्री|upAdhyAya|उपाध्याय|dIxita|दीक्षित|tivArI|तिवारी|pANDeya|पाण्डेय|shukla|शुक्ल|tripathi|dwivedi|chaturvedi)").unwrap()
        })
        .is_match(&header_txt)
    {
        return Some(("Vaidika Brāhmaṇa".into(), "header-vaidika".into()));
    }

    None
}

/// Insert or update `denomination` and optional `geni_id` + `Geni.com` source + genealogy URL links.
pub fn upsert_frontmatter_and_geni_links(
    content: &str,
    denomination: Option<&str>,
    geni_link: Option<(&str, &str, &str, Option<&str>)>, // (geni_id, geni_name, root_id, rel_to_root)
    lastmod: Option<&str>,
    overwrite: bool,
) -> Result<(String, bool), String> {
    let Some(rest) = content.strip_prefix("+++") else {
        return Err("missing opening +++ frontmatter".into());
    };
    let Some(end_idx) = rest.find("\n+++") else {
        return Err("missing closing +++ frontmatter".into());
    };
    let fm_raw = &rest[..end_idx];
    let after_fm = &rest[end_idx..]; // starts with "\n+++"

    let fm_val: toml::Value =
        toml::from_str(fm_raw).map_err(|e| format!("invalid TOML frontmatter: {e}"))?;
    let mut lines: Vec<String> = fm_raw.lines().map(|l| l.to_string()).collect();
    let mut changed = false;

    if let Some(denom) = denomination {
        let existing = fm_val
            .get("denomination")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let should_set = match &existing {
            None => true,
            Some(ex) => overwrite && ex != denom,
        };
        if should_set {
            let escaped = toml::Value::String(denom.to_string()).to_string();
            if existing.is_some() {
                static DENOM_LINE_RE: OnceLock<Regex> = OnceLock::new();
                let re = DENOM_LINE_RE.get_or_init(|| Regex::new(r"^denomination\s*=").unwrap());
                for line in &mut lines {
                    if re.is_match(line) {
                        *line = format!("denomination = {escaped}");
                    }
                }
            } else {
                let insert_after = ["location", "family_unit", "status", "cast", "title"]
                    .iter()
                    .find_map(|k| {
                        lines
                            .iter()
                            .position(|l| l.starts_with(k) && l[k.len()..].trim_start().starts_with('='))
                    });
                let pos = insert_after.map(|i| i + 1).unwrap_or(lines.len());
                lines.insert(pos, format!("denomination = {escaped}"));
            }
            changed = true;
        }
    }

    let mut body_out = after_fm.to_string();
    if let Some((gid, gname, root_id, rel_to_root)) = geni_link {
        let existing_gid = fm_val.get("geni_id").and_then(|v| v.as_str());
        if existing_gid.is_none() {
            let gid_escaped = toml::Value::String(gid.to_string()).to_string();
            let insert_after = ["family_unit", "denomination", "location", "status", "cast", "title"]
                .iter()
                .find_map(|k| {
                    lines
                        .iter()
                        .position(|l| l.starts_with(k) && l[k.len()..].trim_start().starts_with('='))
                });
            let pos = insert_after.map(|i| i + 1).unwrap_or(lines.len());
            lines.insert(pos, format!("geni_id = {gid_escaped}"));
            changed = true;
        }

        // Ensure "Geni.com" in sources = [...]
        let has_geni_src = fm_val
            .get("sources")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str())
                    .any(|s| s.eq_ignore_ascii_case("Geni.com"))
            })
            .unwrap_or(false);
        if !has_geni_src {
            if let Some(src_line) = lines
                .iter_mut()
                .find(|l| l.starts_with("sources") && l["sources".len()..].trim_start().starts_with('='))
            {
                if let Some(rbracket) = src_line.rfind(']') {
                    let inner = src_line[..rbracket].trim_end();
                    let sep = if inner.ends_with('[') { "" } else { ", " };
                    *src_line = format!("{inner}{sep}\"Geni.com\"]");
                    changed = true;
                }
            } else {
                lines.push("sources = [\"Geni.com\"]".to_string());
                changed = true;
            }
        }

        // Ensure genealogy URL link in body
        if !body_out.contains("interests/private/genealogy/?id=") {
            let p_url = genealogy_person_url(gid);
            let label = if gname.trim().is_empty() {
                format!("Geni {gid}")
            } else {
                format!("{gname} [{gid}]")
            };
            let rel_note = rel_to_root
                .filter(|s| !s.is_empty())
                .map(|r| format!(" ({r})"))
                .unwrap_or_default();
            let link_md = if gid == root_id {
                format!("[{label}]({p_url}){rel_note}")
            } else {
                let k_url = genealogy_kinship_url(root_id, gid);
                format!("[{label}]({p_url}){rel_note} · [kinship]({k_url})")
            };

            let body_lines: Vec<String> = body_out.lines().map(|l| l.to_string()).collect();
            let mut new_body_lines = Vec::with_capacity(body_lines.len() + 2);
            let mut inserted = false;
            for line in &body_lines {
                if !inserted && line.trim_start().starts_with("- **Geni Kinship:**") {
                    new_body_lines.push(format!("{line} · {link_md}"));
                    inserted = true;
                } else {
                    new_body_lines.push(line.clone());
                }
            }
            if !inserted {
                new_body_lines.clear();
                for line in &body_lines {
                    new_body_lines.push(line.clone());
                    let t = line.trim();
                    if !inserted
                        && (t.starts_with("## Baseline Profile")
                            || t.starts_with("## Geni & Google Contacts")
                            || t.starts_with("## Google Contacts")
                            || t.starts_with("## Profile & Background"))
                    {
                        new_body_lines.push(format!("- **Geni:** {link_md}"));
                        inserted = true;
                    }
                }
            }
            if !inserted {
                new_body_lines.clear();
                for line in &body_lines {
                    new_body_lines.push(line.clone());
                    if !inserted && line.trim() == "+++" {
                        new_body_lines.push(String::new());
                        new_body_lines.push(format!("- **Geni:** {link_md}"));
                        inserted = true;
                    }
                }
            }
            let trailing_nl = body_out.ends_with('\n');
            body_out = new_body_lines.join("\n");
            if trailing_nl && !body_out.ends_with('\n') {
                body_out.push('\n');
            }
            changed = true;
        }
    }

    if !changed {
        return Ok((content.to_string(), false));
    }

    if let Some(dt) = lastmod {
        let dt_escaped = toml::Value::String(dt.to_string()).to_string();
        if let Some(lm_line) = lines
            .iter_mut()
            .find(|l| l.starts_with("lastmod") && l["lastmod".len()..].trim_start().starts_with('='))
        {
            *lm_line = format!("lastmod = {dt_escaped}");
        }
    }

    let new_fm = lines.join("\n");
    toml::from_str::<toml::Value>(&new_fm)
        .map_err(|e| format!("TOML validation failed after edit: {e}"))?;

    Ok((format!("+++{new_fm}{body_out}"), true))
}

/// Insert or update `denomination = "..."` inside a Hugo TOML frontmatter block (`+++ ... +++`).
pub fn upsert_frontmatter_denomination(
    content: &str,
    denomination: &str,
    lastmod: Option<&str>,
    overwrite: bool,
) -> Result<(String, bool), String> {
    upsert_frontmatter_and_geni_links(content, Some(denomination), None, lastmod, overwrite)
}

pub fn run_janah_denominations(
    janah_dir: &Path,
    geni_file: Option<&Path>,
    wa_dump_dir: Option<&Path>,
    today: &str,
    apply: bool,
    overwrite: bool,
    link_geni: bool,
) -> Result<DenominationReport, String> {
    if !janah_dir.is_dir() {
        return Err(format!("janaH directory not found: {}", janah_dir.display()));
    }

    let geni_idx = if let Some(gf) = geni_file {
        if gf.is_file() {
            let gen = load_genealogy(gf)?;
            Some(build_hebbar_clan_index(&gen))
        } else {
            None
        }
    } else {
        let def = default_geni_file();
        if def.is_file() {
            let gen = load_genealogy(&def)?;
            Some(build_hebbar_clan_index(&gen))
        } else {
            None
        }
    };

    let wa_map = match wa_dump_dir {
        Some(dd) => load_wa_denom_groups(dd)?,
        None => match resolve_dump_dir(None) {
            Ok(dd) => load_wa_denom_groups(&dd)?,
            Err(_) => HashMap::new(),
        },
    };

    let mut md_paths: Vec<PathBuf> = WalkDir::new(janah_dir)
        .into_iter()
        .filter_map(|r| r.ok())
        .filter(|e| {
            e.file_type().is_file()
                && e.path().extension().and_then(|s| s.to_str()) == Some("md")
                && e.file_name().to_str() != Some("_index.md")
                && !e
                    .path()
                    .strip_prefix(janah_dir)
                    .map(|r| r.starts_with("xetrashaH"))
                    .unwrap_or(false)
        })
        .map(|e| e.path().to_path_buf())
        .collect();
    md_paths.sort();

    let total_files = md_paths.len();
    let mut items = Vec::new();
    let mut counts_by_denomination: BTreeMap<String, usize> = BTreeMap::new();
    let mut unclassified_sample = Vec::new();
    let mut classified = 0usize;
    let mut geni_linked = 0usize;
    let mut updated = 0usize;
    let mut unchanged = 0usize;
    let mut unclassified = 0usize;

    for path in md_paths {
        let rel = path
            .strip_prefix(janah_dir)
            .map(|r| r.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        let entry = parse_jana_file(janah_dir, &path)?;
        let raw_content =
            fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;

        let prev = extract_str(&entry.raw_fm, "denomination");
        let other_names = extract_str_array(&entry.raw_fm, "other_names");
        let google_names = extract_str_array(&entry.raw_fm, "google_contact_names");
        let explicit_gid = extract_str(&entry.raw_fm, "geni_id");
        let b_gids = body_geni_ids(&entry.raw_body);

        let mut wa_grps: HashSet<WaDenomGroup> = HashSet::new();
        let phone_fm = extract_str(&entry.raw_fm, "phone").unwrap_or_default();
        for k in extract_phone_keys(&format!("{phone_fm}\n{}", entry.raw_body)) {
            if let Some(gs) = wa_map.get(&k) {
                wa_grps.extend(gs.iter().copied());
            }
        }
        let pk_fm = phone_key_from_str(&phone_fm);
        if pk_fm.len() == 10 {
            if let Some(gs) = wa_map.get(&pk_fm) {
                wa_grps.extend(gs.iter().copied());
            }
        }

        let mut cand_names = Vec::new();
        cand_names.extend(other_names.iter().cloned());
        cand_names.extend(google_names.iter().cloned());
        cand_names.push(entry.title.clone());

        let geni_match = geni_idx.as_ref().and_then(|idx| {
            idx.match_profile(explicit_gid.as_deref(), &b_gids, &cand_names)
        });
        let family_geni_match = if link_geni {
            geni_idx.as_ref().and_then(|idx| {
                if let Some(ref eg) = explicit_gid {
                    let nm = idx.all_people_names.get(eg).cloned().unwrap_or_default();
                    let rel_r = idx
                        .rel_candidates
                        .iter()
                        .find(|r| r.id == *eg)
                        .map(|r| r.rel_to_root.clone());
                    return Some(GeniHebbarMatch {
                        geni_id: eg.clone(),
                        geni_name: nm,
                        rel_to_root: rel_r,
                        matched_by: "existing_geni_id".into(),
                    });
                }
                idx.match_family_subdir(&rel, &entry.title, &other_names, &google_names)
                    .or_else(|| geni_match.clone())
            })
        } else {
            None
        };

        let class_res = classify_profile_denomination(
            &rel,
            &entry.title,
            &other_names,
            &google_names,
            &entry.groups,
            &entry.raw_body,
            &wa_grps,
            geni_match.as_ref(),
        );

        let effective_geni_for_file = if link_geni {
            if let Some(ref fg) = family_geni_match {
                // Ensure a standalone non-Hebbar profile didn't get matched to Hebbar Geni accidentally
                if fg.matched_by == "geni_name"
                    && !class_res
                        .as_ref()
                        .map(|(d, _)| d.starts_with("Hebbar"))
                        .unwrap_or(false)
                {
                    None
                } else {
                    Some(fg.clone())
                }
            } else {
                None
            }
        } else {
            None
        };

        if class_res.is_none() && effective_geni_for_file.is_none() {
            unclassified += 1;
            if unclassified_sample.len() < 40 {
                unclassified_sample.push(format!("{rel} ({})", entry.title));
            }
            continue;
        }

        let (denom_opt, denom_label, reason) = match class_res {
            Some((d, r)) => {
                classified += 1;
                *counts_by_denomination.entry(d.clone()).or_insert(0) += 1;
                (Some(d.clone()), d, r)
            }
            None => (None, String::new(), "geni-only".to_string()),
        };

        let root_id_str = geni_idx
            .as_ref()
            .map(|i| i.root_id.as_str())
            .unwrap_or("6000000001408151471");
        let g_tuple = effective_geni_for_file.as_ref().map(|gm| {
            geni_linked += 1;
            (
                gm.geni_id.as_str(),
                gm.geni_name.as_str(),
                root_id_str,
                gm.rel_to_root.as_deref(),
            )
        });

        let (new_content, changed) = upsert_frontmatter_and_geni_links(
            &raw_content,
            denom_opt.as_deref(),
            g_tuple,
            Some(today),
            overwrite,
        )?;
        if changed {
            if apply {
                fs::write(&path, new_content)
                    .map_err(|e| format!("write {}: {e}", path.display()))?;
            }
            updated += 1;
        } else {
            unchanged += 1;
        }

        items.push(DenominationItem {
            rel_path: rel,
            title: entry.title,
            previous: prev,
            denomination: denom_label,
            reason,
            geni_id: effective_geni_for_file.as_ref().map(|g| g.geni_id.clone()),
            genealogy_url: effective_geni_for_file
                .as_ref()
                .map(|g| genealogy_person_url(&g.geni_id)),
            updated: changed,
        });
    }

    Ok(DenominationReport {
        janah_dir: janah_dir.display().to_string(),
        total_files,
        classified,
        geni_linked,
        updated,
        unchanged,
        unclassified,
        counts_by_denomination,
        items,
        unclassified_sample,
    })
}

pub fn format_denomination_report(r: &DenominationReport, apply: bool) -> String {
    let mut out = String::new();
    let mode = if apply { "APPLIED" } else { "DRY-RUN" };
    out.push_str(&format!(
        "[{mode}] janaH={}\nTotal={} | Classified={} | GeniLinked={} | Updated={} | Unchanged={} | Unclassified={}\n\n=== COUNTS BY DENOMINATION ===\n",
        r.janah_dir, r.total_files, r.classified, r.geni_linked, r.updated, r.unchanged, r.unclassified
    ));
    for (k, v) in &r.counts_by_denomination {
        out.push_str(&format!("  {:32} : {}\n", k, v));
    }
    out.push_str("\n=== HEBBAR ŚRĪVAIṢṆAVA (CLANSFOLK) ===\n");
    for it in r
        .items
        .iter()
        .filter(|i| i.denomination.starts_with("Hebbar"))
    {
        let gtag = it
            .genealogy_url
            .as_deref()
            .map(|u| format!(" | {u}"))
            .unwrap_or_default();
        out.push_str(&format!(
            "  {:58} | {:26} | {}{}\n",
            it.rel_path, it.title, it.reason, gtag
        ));
    }
    let non_hebbar_geni: Vec<&DenominationItem> = r
        .items
        .iter()
        .filter(|i| !i.denomination.starts_with("Hebbar") && i.genealogy_url.is_some())
        .collect();
    if !non_hebbar_geni.is_empty() {
        out.push_str("\n=== OTHER GENI-LINKED PROFILES ===\n");
        for it in non_hebbar_geni {
            out.push_str(&format!(
                "  {:58} | {:26} | {}\n",
                it.rel_path,
                it.denomination,
                it.genealogy_url.as_deref().unwrap_or("")
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scraping::geni::GeniPerson;
    use tempfile::TempDir;

    fn mk_geni_person(id: &str, name: &str, rel_to_root: Option<&str>) -> GeniPerson {
        GeniPerson {
            id: id.into(),
            name: name.into(),
            url: String::new(),
            first_name: None,
            middle_name: None,
            last_name: None,
            gender: None,
            deceased: false,
            birth: None,
            birth_year: None,
            death: None,
            death_year: None,
            location: None,
            rel_to_root: rel_to_root.map(|s| s.into()),
            rel_to_spouse: None,
            immediate_family_text: None,
            parents: vec![],
            spouses: vec![],
            children: vec![],
            siblings: vec![],
            managed_by: None,
            privacy: None,
            capped_branch_hop: None,
        }
    }

    #[test]
    fn test_hebbar_clan_graph_blocks_smarta_and_capped_and_avoids_false_positives() {
        let mut people = BTreeMap::new();
        let mut root = mk_geni_person("1", "Vishvas Iyengar Vasuki", Some("yourself"));
        root.spouses = vec!["2".into()];
        root.siblings = vec!["3".into()];
        root.parents = vec!["4".into()];

        let mut shruthi = mk_geni_person("2", "Shruthi Viswanath", Some("your wife"));
        shruthi.parents = vec!["5".into()];
        let shruthi_dad = mk_geni_person("5", "Viswanath Dindagur", Some("your father-in-law"));

        let mut vidya = mk_geni_person("3", "Vidya Vasuki", Some("your sister"));
        vidya.spouses = vec!["6".into()];
        let mut ravi = mk_geni_person("6", "Ravi Mallikarjunaiah", None);
        ravi.capped_branch_hop = Some(0);

        let mut father = mk_geni_person("4", "Vasuki Kadaba", Some("your father"));
        father.siblings = vec!["7".into()];
        let mut uncle = mk_geni_person("7", "Jagadeesh R Kadaba", Some("your uncle"));
        uncle.capped_branch_hop = None;

        let mut distant_hebbar = mk_geni_person("8", "Dr HN Keshava Babu Hiremagalur", None);
        distant_hebbar.parents = vec!["7".into()];
        uncle.children = vec!["8".into()];

        let mut capped = mk_geni_person("9", "Capped NonBrahmana", None);
        capped.capped_branch_hop = Some(1);
        capped.parents = vec!["6".into()];

        people.insert("1".into(), root);
        people.insert("2".into(), shruthi);
        people.insert("3".into(), vidya);
        people.insert("4".into(), father);
        people.insert("5".into(), shruthi_dad);
        people.insert("6".into(), ravi);
        people.insert("7".into(), uncle);
        people.insert("8".into(), distant_hebbar);
        people.insert("9".into(), capped);

        let gen = GeniGenealogy {
            root_id: "1".into(),
            spouse_root_id: Some("2".into()),
            scraped_at: String::new(),
            total_people: people.len(),
            unions: vec![],
            people,
        };

        let idx = build_hebbar_clan_index(&gen);
        assert!(idx.ids.contains("1"));
        assert!(idx.ids.contains("3"));
        assert!(idx.ids.contains("4"));
        assert!(idx.ids.contains("7"));
        assert!(idx.ids.contains("8"));
        assert!(!idx.ids.contains("2"));
        assert!(!idx.ids.contains("5"));
        assert!(!idx.ids.contains("6"));
        assert!(!idx.ids.contains("9"));

        // Matches distant Hebbar by 2+ tokens with distinctive village token
        let m = idx
            .match_profile(None, &[], &["Keshava Babu Hiremagalur".into()])
            .unwrap();
        assert_eq!(m.geni_id, "8");

        // Does NOT false-match single generic token
        assert!(idx
            .match_profile(None, &[], &["Vishvas".into()])
            .is_none());
    }

    #[test]
    fn test_classify_denomination_noise_guards_and_toml_upsert() {
        // 1. Neighbor mention should NOT mark Telugu parent as Hebbar
        let d_neighbor = classify_profile_denomination(
            "hinduparenting-rekhA.md",
            "रेखा",
            &[],
            &[],
            &[],
            "## Profile & Background\n- **Background:** Bengaluru Telugu parent (`Hebbar Iyengar neighbors`).\n",
            &HashSet::new(),
            None,
        );
        assert!(d_neighbor.is_none());

        // 2. [WA ME] mention should NOT mark Śākta as Gauḍīya/ISKCON or Vaikhānasa
        let d_sakta = classify_profile_denomination(
            "shrIkaraH.md",
            "श्रीकरः",
            &[],
            &[],
            &[],
            "- **Through 2024** (Telegram): [TG 2024-01-01 ME] iskcon sahakAranagar\n## Relationship Assessment\nŚākta worship.\n",
            &HashSet::new(),
            None,
        );
        assert_eq!(d_sakta.unwrap().0, "Śākta");

        // 3. Upsert TOML frontmatter cleanly without overwriting unless overwrite=true
        let td = TempDir::new().unwrap();
        let fp = td.path().join("test.md");
        let src = "+++\ntitle = \"Test\"\nlastmod = \"2026-12-28\"\nfamily_unit = \"standalone\"\nlocation = \"BLR\"\n+++\n\nBody\n";
        fs::write(&fp, src).unwrap();

        let (out1, ch1) =
            upsert_frontmatter_denomination(src, "Hebbar Śrīvaiṣṇava", Some("2026-12-29"), false)
                .unwrap();
        assert!(ch1);
        assert!(out1.contains("denomination = \"Hebbar Śrīvaiṣṇava\""));
        assert!(out1.contains("lastmod = \"2026-12-29\""));

        let (_out2, ch2) =
            upsert_frontmatter_denomination(&out1, "Mādhva", Some("2026-12-29"), false).unwrap();
        assert!(!ch2);

        let (out3, ch3) = upsert_frontmatter_and_geni_links(
            &out1,
            Some("Hebbar Śrīvaiṣṇava"),
            Some(("6000000001447975477", "Narasimhan Srinath Grama", "6000000001408151471", Some("your aunt's brother"))),
            Some("2026-12-29"),
            false,
        )
        .unwrap();
        assert!(ch3);
        assert!(out3.contains("geni_id = \"6000000001447975477\""));
        assert!(out3.contains("sources = [\"Geni.com\"]"));
        assert!(out3.contains("https://vishvasa.github.io/interests/private/genealogy/?id=6000000001447975477"));
        assert!(out3.contains("https://vishvasa.github.io/interests/private/genealogy/?from=6000000001408151471&to=6000000001447975477"));
    }
}
