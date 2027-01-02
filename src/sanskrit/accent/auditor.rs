//! Port of `doc_curation.sanskrit.accent.auditor`.
//!
//! Corpus-wide diagnostic auditor for padapATha (yAntrikaH) and vishvAsa-prastutiH blocks.
//! The auditor's own logic is in Rust; validator/reconciler/corpus-counter are accessed via
//! Python seams (PyO3 callbacks) where needed for faithful orchestrator behavior.

use fancy_regex::Regex as FRegex;
use regex::Regex;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::OnceLock;

use crate::sanskrit::accent::reconciler::{
    bare_devanagari, get_inherited_padapatha_source, has_us_accents, parse_padapatha_header,
    parse_padapatha_items, syllables_with_marks,
    US_SVARITA, US_UDATTA,
};

pub const US_UDATTA_STR: &str = "\u{1CD3}";
pub const US_SVARITA_STR: &str = "\u{1CD9}";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrakrtiSvaraProfile {
    pub marks: Vec<String>,
    pub sample_form: String,
    pub total_count: i64,
    pub citation: String,
}

pub trait CounterLike {
    fn count(&self, word: &str, corpus: &str) -> i64;
    fn count_with_stem(&self, word: &str, corpus: &str) -> (i64, i64);

    fn prakrti_svara_profiles(&self, _bare_stem: &str, _forbid_corpus: &str) -> Vec<PrakrtiSvaraProfile> {
        Vec::new()
    }

    fn independent_pada_or_stem_count(&self, word: &str, forbid_corpus: &str) -> i64 {
        const CORPORA: &[&str] = &["TS", "RV", "TB", "TK", "AV", "SB-M", "SB-K", "VS-M", "VS-K", "KS", "MS"];
        CORPORA
            .iter()
            .filter(|&&c| c != forbid_corpus)
            .map(|&c| {
                let (exact, stem) = self.count_with_stem(word, c);
                exact.max(stem)
            })
            .sum()
    }
}

pub fn infer_self_corpus_from_path(path: &str) -> &'static str {
    let p = path.replace('\\', "/");
    if p.contains("taittirIyam/sArasvata-vibhAgaH/saMhitA") {
        "TS"
    } else if p.contains("taittirIyam/sArasvata-vibhAgaH/brAhmaNam") {
        "TB"
    } else if p.contains("taittirIyam/sArasvata-vibhAgaH/kAThakam") {
        "TK"
    } else if p.contains("maitrAyaNIyam/saMhitA") {
        "MS"
    } else if p.contains("kAThakam/kaTha-kapiShTalAH/saMhitA") {
        "KS"
    } else if p.contains("vAjasaneyam/mAdhyandinam/saMhitA") {
        "VS-M"
    } else if p.contains("vAjasaneyam/kANvam/saMhitA") {
        "VS-K"
    } else if p.contains("vAjasaneyam/mAdhyandinam/shatapatha-brAhmaNam") {
        "SB-M"
    } else if p.contains("vAjasaneyam/kANvam/shatapatha-brAhmaNam") {
        "SB-K"
    } else if p.contains("shAkalam/saMhitA") {
        "RV"
    } else if p.contains("shaunakam/") {
        "AV"
    } else {
        ""
    }
}


fn re_pp_summary() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^पद-पाठः\s*\(यान्त्रिकः").unwrap())
}
fn re_corpus_count_tag() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\*(?:TS|RV|TB|TK|AV|SB-M|SB-K|ŚB|VS-M|VS-K|VS|KS|MS)\*-\d+(?:/\d+)?").unwrap())
}
pub fn corpus_count_tag_re_pattern() -> &'static str {
    r"\*(?:TS|RV|TB|TK|AV|SB-M|SB-K|ŚB|VS-M|VS-K|VS|KS|MS)\*-\d+(?:/\d+)?"
}
fn re_sutra_ref() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?:पा[॰०]|फि[॰०]|उणा(?:दि)?[॰०]|वा[॰०])").unwrap())
}
fn re_svara_mark() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[\u{1CD3}\u{1CD9}]").unwrap())
}
fn re_halanta_accent() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"्[\u{1CD3}\u{1CD9}\u{0951}\u{0952}]").unwrap())
}
fn re_gati_kta_antodatta() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(concat!(
            r"^(?:(?:प्र|परा|अप|सम्|अनु|अव|निस्|निः|निर्|वि|आ|नि|अधि|अपि|अति|उत्|उद्|अभि|प्रति|परि|उप)-)?",
            r"(?:प्र|परा|अप|सम्|अनु|अव|निस्|निः|निर्|वि|आ|नि|अधि|अपि|अति|उत्|उद्|अभि|प्रति|परि|उप)-",
            r"(?:गत|नत|सूत|युक्त|भूत|कृत|हृत|हित|दत्त|मुक्त|स्थित|जात|सृष्ट|पूत|भृत|मित|श्रित|यात|हत|पतित|उक्त|इष्ट|उदित|अर्पित|जुष्ट|नुत्त|क्षिप्त|तप्त|दीप्त|गुप्त|लब्ध|सिद्ध|बद्ध|रुद्ध|वृद्ध|दग्ध|भग्न|मग्न|लग्न|भिन्न|छिन्न|पन्न|सन्न|छन्न|तत|मत|रत|वृत|धृत|स्मृत|श्रुत|स्तुत|हुत|च्युत|प्लुत|द्रुत|लुप्त|शान्त|कान्त|दान्त|क्लान्त|श्रान्त|क्रान्त|भ्रान्त)",
            r"[ािीुूेैोौँंः]*[\u{1CD3}\u{1CD9}][ःंम्न्स्येािीुूैौ]*$"
        ))
        .unwrap()
    })
}
fn re_hyph_gati_prefix() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"^(?:प्र|परा|अप|सम्|अनु|अव|निस्|निः|निर्|वि|आ|नि|अधि|अपि|अति|उत्|उद्|अभि|प्रति|परि|उप)[\u{1CD3}\u{1CD9}]?-")
            .unwrap()
    })
}
fn re_unadi_numbered() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"उणा(?:दि)?[॰०.]\s*[०-९\d]").unwrap())
}
fn re_dash_comm() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| FRegex::new(r"[—–]\s*(हरदत्त-सायणौ|भास्कर-सायणौ|सायण-भास्करौ|भास्कर-रामानुजौ|भट्टभास्करः|हरदत्तः|भास्करः|सायणः|रङ्गरामानुजः|शङ्करः)(?=\s*(?:[,;)]|$))").unwrap())
}
fn re_strict_comm_svara() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?:उदात्त|अनुदात्त|स्वरित|निघात|प्रकृतिस्वर|स्वरव्यत्यय|स्वरान्यत्व|आद्युदात्त|अन्तोदात्त|मध्योदात्त|नित्स्वर|चित्स्वर|लित्स्वर|तित्स्वर|प्रत्ययस्वर|परादिश्छन्दसि|समासस्य|यतोऽनाव|अविद्यमानवत्|छान्दस|छन्दसि|सुपां सुलुक्|ह एति|नित्त्वात्|चित्त्वात्|लित्त्वात्|पित्त्वात्|प्रत्ययात्|स्वरः|स्वरेण|स्वरात्|स्वरं|स्वरत्व|स्वराः)").unwrap())
}
fn re_inflected_p0_endings() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| FRegex::new(r"(?:(?<!^)ए|आत्|(?<!्)स्य|भिः|भ्यः|एण|एन|अया|एषु|आसु|इषु|उषु)$").unwrap())
}
fn re_mark_strip() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[᳓᳙॒᳜॑᳚᳛\-\*~\[\]|]").unwrap())
}
fn re_tag_token() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\*(TS|RV|TB|TK|AV|SB-M|SB-K|ŚB|VS-M|VS-K|VS|KS|MS)\*(?:-([0-9]+(?:/[0-9]+)?))?").unwrap())
}
fn re_frontmatter() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?s)^\+\+\+.*?\+\+\+\s*").unwrap())
}
fn re_svara_824_seg() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(&format!(r"([^\s{}{}\-\u0900-\u0903\u0940-\u0944\u0962-\u0963]*){}", US_UDATTA, US_SVARITA, US_SVARITA)).unwrap())
}

fn particle_p0_set() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| ["उत","इह","अत्र","मा","च","वा","हि","तु","वै","उ","अध","अथ","एव","इति"].into_iter().collect())
}
fn upasarga_bare_set() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| ["प्र","परा","अप","सम्","अनु","अव","निस्","निर्","दुस्","दुर्","वि","आ","नि","अधि","अपि","अति","सु","उत्","उद्","अभि","प्रति","परि","उप"].into_iter().collect())
}
pub fn pure_voc_sg_set() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| [
        "अग्ने","इन्द्र","वरुण","देव","राजन्","जातवेदः","बृहस्पते","प्रजापते","पृथिवि","सवितः","वायो","विष्णो","सोम","मघवन्","शक्र","रुद्र","ब्रह्मन्","भगवन्","अश्विन्","पूषन्","वाचस्पते","वनस्पते","गृहपते","विश्वकर्मन्","देवि","राज्ञि","सरस्वति","ओषधे","अदिते","इन्द्राणि","वरुणानि","अर्यमन्","पते","नृपते","गोपते","विश्पते","भूतपते","पशुपते","क्षेत्रपते","सखे","ऋषे","अद्रिवः","हरिवः","शचीवः","वज्रिन्","विभावसो"
    ].into_iter().collect())
}
fn yv_corpora() -> &'static [&'static str] {
    static S: [&str; 9] = ["TS","TB","TK","SB-M","SB-K","VS-M","VS-K","KS","MS"];
    &S
}
fn rv_av_only_set() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| ["RV","AV"].into_iter().collect())
}

#[derive(Clone, Debug)]
pub struct CanonicalPadapathaBlock {
    pub pp_summary: String,
    pub pp_body: String,
    pub mula: String,
    pub vp: String,
    pub commentaries: BTreeMap<String, String>,
}

#[derive(Clone, Debug)]
pub struct AuditFinding {
    pub category: String,
    pub path: String,
    pub line: String,
    pub detail: String,
}

#[derive(Clone, Debug, Default)]
pub struct CorpusAuditReport {
    pub files_scanned: usize,
    pub blocks_scanned: usize,
    pub findings: Vec<AuditFinding>,
}

impl CorpusAuditReport {
    pub fn counts(&self) -> BTreeMap<String, usize> {
        let mut m: BTreeMap<String, usize> = BTreeMap::new();
        for f in &self.findings { *m.entry(f.category.clone()).or_insert(0) += 1; }
        m
    }
    pub fn by_category(&self) -> BTreeMap<String, Vec<AuditFinding>> {
        let mut m: BTreeMap<String, Vec<AuditFinding>> = BTreeMap::new();
        for f in &self.findings { m.entry(f.category.clone()).or_default().push(f.clone()); }
        m
    }
    pub fn format_summary(&self, max_per_category: usize) -> String {
        let mut lines: Vec<String> = Vec::new();
        lines.push(format!("Files scanned: {} | Canonical padapāṭha blocks: {} | Findings: {}", self.files_scanned, self.blocks_scanned, self.findings.len()));
        let counts = self.counts();
        if counts.is_empty() { lines.push("No findings.".to_string()); return lines.join("\n"); }
        lines.push(String::new());
        lines.push("Counts by category:".to_string());
        for (cat, cnt) in &counts { lines.push(format!("  {}: {}", cat, cnt)); }
        if max_per_category > 0 {
            let grouped = self.by_category();
            let mut cats: Vec<_> = grouped.keys().cloned().collect();
            cats.sort();
            for cat in cats {
                let items = grouped.get(&cat).unwrap();
                lines.push(String::new());
                lines.push(format!("--- {} ({}) ---", cat, items.len()));
                for it in items.iter().take(max_per_category) {
                    let suffix = if it.detail.is_empty() { String::new() } else { format!("  [{}]", it.detail) };
                    lines.push(format!("  {}: {}{}", it.path, it.line, suffix));
                }
                if items.len() > max_per_category {
                    lines.push(format!("  ... ({} more)", items.len() - max_per_category));
                }
            }
        }
        lines.join("\n")
    }
}

pub fn strip_js_includes(text: &str) -> String {
    // Use reconciler's find_js_include_spans (it exists there) via md_curation-like scan? 
    // Simpler: remove <div class="js_include"...>...</div> spans by a conservative regex over the same pattern as python.
    // But better to use md_curation include seeker through Rust crate when possible.
    // Fallback: manual scan for js_include divs.
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    let bytes = text.as_bytes();
    while i < bytes.len() {
        if text[i..].starts_with("<div") {
            // find end of this tag
            if let Some(gt) = text[i..].find('>') {
                let tag = &text[i..i+gt+1];
                if tag.contains("js_include") {
                    // find matching closing </div>
                    let mut depth = 1usize;
                    let mut j = i + gt + 1;
                    while j < text.len() {
                        if text[j..].starts_with("<div") { depth += 1; if let Some(g)=text[j..].find('>'){ j+=g+1; continue;} else { break; } }
                        if text[j..].starts_with("</div>") { depth -= 1; j += 6; if depth == 0 { break; } continue; }
                        // advance by char
                        let ch = text[j..].chars().next().unwrap();
                        j += ch.len_utf8();
                    }
                    i = j;
                    continue;
                }
            }
        }
        let ch = text[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

pub fn strip_marks_for_probe(s: &str) -> String {
    re_mark_strip().replace_all(s, "").to_string()
}

fn stem_probes(ar: &str, r: &str) -> Vec<String> {
    let mut probes: HashSet<String> = HashSet::new();
    for raw in [ar, r] {
        let mut w = strip_marks_for_probe(raw);
        // strip trailing visarga/ma/n/halant-like endings
        w = Regex::new(r"[ःम्न्]$").unwrap().replace(&w, "").to_string();
        let chars: Vec<char> = w.chars().collect();
        if chars.len() >= 3 {
            let n = chars.len().min(5);
            probes.insert(chars[..n].iter().collect());
            if chars.len() >= 5 { probes.insert(chars[..4].iter().collect()); }
        } else if chars.len() >= 2 {
            probes.insert(w);
        }
    }
    let mut v: Vec<String> = probes.into_iter().collect();
    v.sort_by(|a,b| b.chars().count().cmp(&a.chars().count()).then(a.cmp(b)));
    v
}

fn commentator_keys_from_title(title: &str) -> Vec<String> {
    let mut keys = Vec::new();
    if title.contains("हरदत्त") { keys.push("हरदत्तः".to_string()); }
    if title.contains("भास्कर") && !title.contains("विनियोग") && !title.contains("अवतारिका") { keys.push("भास्करः".to_string()); }
    if title.contains("सायण") && !title.contains("विनियोग") { keys.push("सायणः".to_string()); }
    if title.contains("रङ्ग") { keys.push("रङ्गरामानुजः".to_string()); }
    if title.contains("शङ्कर") || title.contains("शंकर") { keys.push("शङ्करः".to_string()); }
    keys
}

fn needed_commentators(cited: &str) -> Vec<String> {
    match cited {
        "हरदत्त-सायणौ" => vec!["हरदत्तः".into(), "सायणः".into()],
        "भास्कर-सायणौ" | "सायण-भास्करौ" => vec!["भास्करः".into(), "सायणः".into()],
        "भास्कर-रामानुजौ" => vec!["भास्करः".into(), "रङ्गरामानुजः".into()],
        "भट्टभास्करः" => vec!["भास्करः".into()],
        _ => vec![cited.to_string()],
    }
}

fn to_us_accents_text(text: &str) -> String {
    // Use sanscript crate's to_us_accents via reconciler helper logic not exposed directly;
    // call sanscript::accent::to_us_accents.
    let mut params = sanscript::accent::UsAccentParams::default();
    params.pauses = "[।॥,;]+".to_string();
    params.skip_pattern = r"\+\+\+(?:.+?)\+\+\+".to_string();
    sanscript::accent::to_us_accents(text, &params)
}

fn has_svara_mark(s: &str) -> bool { re_svara_mark().is_match(s) }

#[derive(Clone, Debug)]
struct DetailsBlockLite {
    title: String,
    body: String,
    body_raw: String,
    start: usize,
    end: usize,
}


pub fn extract_canonical_padapatha_blocks(
    markdown_text: &str,
    paired_vp_text: Option<&str>,
    summary_include_substring: Option<&str>,
) -> Vec<CanonicalPadapathaBlock> {
    let own_txt = strip_js_includes(markdown_text);
    let dmatches = md_curation::content_processor::details::common::parse_details(&own_txt, None, true, true, false, false).unwrap_or_default();
    let vp_paired_clean: Option<String> = paired_vp_text.map(|vp| {
        let vp_body = re_frontmatter().replace(vp, "").to_string();
        strip_js_includes(&vp_body).trim().to_string()
    });

    let mut results: Vec<CanonicalPadapathaBlock> = Vec::new();
    for (idx, m) in dmatches.iter().enumerate() {
        let summ = m.title.trim().to_string();
        if !re_pp_summary().is_match(&summ) { continue; }
        if let Some(sub) = summary_include_substring {
            if !summ.contains(sub) { continue; }
        }
        let pp_body = m.body_raw.clone();
        let pp_shakha = parse_padapatha_header(&summ).0;
        let mut mula = String::new();
        let mut mula_fallback = String::new();
        let mut vp: Option<String> = vp_paired_clean.clone();
        let mut seen_prior_pp = false;
        let lookback: isize = if pp_shakha.is_some() { 12 } else { 6 };
        let mut j: isize = idx as isize - 1;
        let char_to_byte = |s: &str, ci: usize| -> usize { s.char_indices().nth(ci).map(|(b,_)| b).unwrap_or(s.len()) };
        while j >= 0 && j >= (idx as isize - lookback) {
            let ju = j as usize;
            let bstart = char_to_byte(&own_txt, dmatches[ju].end).min(own_txt.len());
            let bend = char_to_byte(&own_txt, m.start).min(own_txt.len());
            let between = if bstart <= bend { &own_txt[bstart..bend] } else { "" };
            if between.contains("\n##") { break; }
            let ps = dmatches[ju].title.trim();
            if ps.starts_with("मूलम्") {
                if !seen_prior_pp {
                    if ps.contains("विस्वर") {
                        if mula_fallback.is_empty() { mula_fallback = dmatches[ju].body_raw.clone(); }
                    } else if mula.is_empty() {
                        mula = dmatches[ju].body_raw.clone();
                    }
                }
            } else if ps.contains("विश्वास-प्रस्तुतिः") && vp.is_none() {
                vp = Some(dmatches[ju].body_raw.clone());
                if seen_prior_pp { break; }
            } else if re_pp_summary().is_match(ps) {
                if pp_shakha.is_some() && vp.is_none() {
                    seen_prior_pp = true;
                    j -= 1;
                    continue;
                }
                break;
            }
            j -= 1;
        }
        if mula.is_empty() { mula = mula_fallback; }

        let mut comms: BTreeMap<String, String> = BTreeMap::new();
        let mut k = idx + 1;
        while k < dmatches.len() && k < idx + 12 {
            let ns = dmatches[k].title.trim();
            if ns.starts_with("मूलम्") || ns.contains("विश्वास-प्रस्तुतिः") || re_pp_summary().is_match(ns) { break; }
            let body = dmatches[k].body_raw.clone();
            for ckey in commentator_keys_from_title(ns) {
                let e = comms.entry(ckey).or_insert_with(String::new);
                if !e.is_empty() { e.push('\n'); }
                e.push_str(body.trim());
                *e = e.trim().to_string();
            }
            k += 1;
        }

        results.push(CanonicalPadapathaBlock { pp_summary: summ, pp_body, mula, vp: vp.unwrap_or_default(), commentaries: comms });
    }
    results
}

pub fn audit_vp_file_for_tiikaa_includes(vp_text: &str, path: &str) -> Vec<AuditFinding> {
    let mut findings: Vec<AuditFinding> = Vec::new();
    // scan for js_include urls
    let re = Regex::new(r#"url="([^"]+)""#).unwrap();
    let mut found_tiikaa = false;
    for cap in re.captures_iter(vp_text) {
        let url = cap.get(1).unwrap().as_str();
        if url.contains("/sarvASh_TIkAH/") {
            findings.push(AuditFinding { category: "vp_includes_tiikaa".into(), path: path.to_string(), line: url.to_string(), detail: "VP file js_includes sarvASh_TIkAH".into() });
            found_tiikaa = true;
        }
    }
    if !found_tiikaa && vp_text.contains("पद-पाठः (यान्त्रिकः") {
        findings.push(AuditFinding { category: "vp_includes_tiikaa".into(), path: path.to_string(), line: "पद-पाठः (यान्त्रिकः)".into(), detail: "VP file contains padapatha block".into() });
    }
    findings
}

fn has_external_ek_vp_include(vp_text: &str) -> bool {
    let re = Regex::new(r#"url="([^"]+)""#).unwrap();
    for cap in re.captures_iter(vp_text) {
        let url = cap.get(1).unwrap().as_str();
        if url.contains("/vishvAsa-prastutiH/") && !url.contains("ekAgnikANDam/") { return true; }
    }
    false
}

fn paired_vp_path(tk_path: &str) -> Option<String> {
    if tk_path.contains("/sarvASh_TIkAH/") {
        let vp = tk_path.replacen("/sarvASh_TIkAH/", "/vishvAsa-prastutiH/", 1);
        if Path::new(&vp).exists() { return Some(vp); }
    }
    None
}

fn to_us(text: &str) -> String { to_us_accents_text(text) }


fn counter_count(counter: Option<&dyn CounterLike>, word: &str, corpus: &str) -> i64 {
    counter.map(|c| c.count(word, corpus)).unwrap_or(0)
}
fn counter_count_with_stem(counter: Option<&dyn CounterLike>, word: &str, corpus: &str) -> (i64,i64) {
    counter.map(|c| c.count_with_stem(word, corpus)).unwrap_or((0,0))
}

fn is_citation_weak_for_override(counter: Option<&dyn CounterLike>, ar: &str, prov: &str) -> (bool, String) {
    let mentions: Vec<(String, Option<String>)> = re_tag_token().captures_iter(prov).map(|c| {
        (c.get(1).unwrap().as_str().to_string(), c.get(2).map(|m| m.as_str().to_string()))
    }).collect();
    let mentioned: HashSet<String> = mentions.iter().map(|(c,_)| c.clone()).collect();
    if mentioned.is_empty() { return (false, String::new()); }
    let rvav: HashSet<String> = ["RV","AV"].iter().map(|s| s.to_string()).collect();
    if !mentioned.is_subset(&rvav) { return (false, String::new()); }
    if re_sutra_ref().is_match(prov) { return (false, String::new()); }
    if re_dash_comm().is_match(prov).unwrap_or(false) { return (false, String::new()); }
    if prov.contains("Weber") || prov.contains("श्रीधरादि") || prov.contains("मते") { return (false, String::new()); }

    if let Some(counter) = counter {
        let mut yv_pos: BTreeMap<String,i64> = BTreeMap::new();
        for c in yv_corpora() {
            let (_e, s) = counter.count_with_stem(ar, c);
            if s > 0 { yv_pos.insert(c.to_string(), s); }
        }
        if !yv_pos.is_empty() {
            return (true, format!("RV/AV-only non-Paninian override against YV-attested {} ({:?})", ar, yv_pos));
        }
        return (false, String::new());
    }
    let weak = mentions.iter().all(|(_,cnt)| cnt.as_ref().map(|x| x.parse::<i64>().unwrap_or(999) <= 2).unwrap_or(true));
    if weak { return (true, format!("RV/AV-only weak non-Paninian override on {}", ar)); }
    (false, String::new())
}

fn re_lut_finite() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?:ता|्धा|ोढा|ूढा|ष्टा)(?:सि|स्मि|स्वः|स्मः|स्थः|स्थ)$").unwrap())
}
fn re_finite_verb_prov() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?:तिङन्त|८\.१\.(?:२[८९]|[३-६][०-९]|७१)|लट्|लिट्|लङ्|लोट्|लुङ्|लृट्|लेट्|विधिलिङ्|आशीर्लिङ्|√)").unwrap())
}
fn re_amredita_prov() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| FRegex::new(r"८\.१\.३(?!\d)|द्विर्वचने|आम्रेडित").unwrap())
}
fn re_kan_prov() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| FRegex::new(r"(?<![अ-औक-ह])कन्(?![अ-औक-ह])").unwrap())
}
fn re_vowel_case_tail() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?:ाम्|म्|ः|ा|ि|ी|ु|ू|े|ो)$").unwrap())
}
fn re_non_tinanta_case_tail() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?:भ्यः|भिः|एषु|आसु|आयै|स्यै|ानाम्|ईनाम्|आनाम्|त्वम्)$").unwrap())
}
fn re_gati_verb_finite() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?:मसि|महे|वहे|ध्वे|ध्वम्|स्व|ताम्|न्तु|न्ति|न्ते|यते|यति|यसि|यामः|यामि|याति|यातु|पातु|हन्तु|ददातु|दधातु|नयतु|भवतु|करोतु|गच्छतु|तिष्ठतु|जायते|वर्तते|बाधते|गच्छति|भवति|करोति|ददाति|दधाति|अजामसि|दध्मसि|नेषम्|मुमुक्तम्|नयताम्|ऋच्छताम्|दहा|दधामि|एहि|वेद)$").unwrap())
}
fn re_naj_62116_stems() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^अ(?:जर|मर|मित्र|मृत)").unwrap())
}
fn re_bad_ng_for_d() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?:पष्ठ-?वाङ्|पष्ठ-?ङ्|दित्य-?वाङ्|तुर्य-?वाङ्|तुरी-?वाङ्|श्वेत-?वाङ्|हव्य-?वाङ्|कव्य-?वाङ्|अनङ्व|वि-?राङ्|सम्-?राङ्|स्व-?राङ्|भ्रात्ङ्व)").unwrap())
}
fn re_ng_bad_ctx() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"ङ्[^कखगघङनमणञ\s]").unwrap())
}

fn amredita_enclitic_set() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| ["ते","मे","नः","वः","त्वा"].into_iter().collect())
}
fn yad_relative_set() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| ["यः","या","यत्","यद्","यम्","याम्","येन","येना","यया","यस्मै","यस्यै","यस्मात्","यस्याः","यस्य","यस्मिन्","यस्याम्","यत्र","यत्रा","यदा","यदि","यदी","यथा","यतः","यर्हि","ये","यौ","याः","यान्","यानि","याभ्याम्","यैः","येभिः","याभिः","येषाम्","यासाम्","येभ्यः","याभ्यः","ययोः","येषु","यासु","यतमः","यतमम्","यतमत्","यतमा","यतमान्","यतमाः","यतरः","यतरम्","यतरत्","यतरान्","यतमेन","यत्कामः","यत्कामम्","यत्कामा","यत्कामाः","यथाकामः","यावान्","यावत्","यावती","यावन्तः","यावन्तम्","यावतीम्","यति","यतिथः","यतिथम्","यतिथीम्","यतिथ्याम्","यावता","यावद्भिः","यादृश्","यादृक्","यादृशः","यादृशी","यादृशम्","यादृशात्","यद्वा","यम्यम्","यथायथा","यद्यत्","यत्रयत्र","योयः"].into_iter().collect())
}
fn clause_boundary_set() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| ["तत्","तद्","सः","सा","तत्र","तदा","तस्मात्","ततः","तथा","अथ","तेन","तया","इति","तम्","ताम्","तस्मै","तस्यै","तस्मिन्","तस्य","तस्याः","तस्याम्","ताः","ते","तौ","तानि","तैः","ताभिः","तेभ्यः","ताभ्यः","तेषाम्","तासाम्","तेषु","तासु","तावान्","तावत्","तावता","तावती","तावतीम्","तावतीभिः","तावन्तः","तावतः"].into_iter().collect())
}
fn lut_exempt_forms() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| ["कर्ता","कर्तारौ","कर्तारः","कर्तासि","कर्तास्मः","कर्तास्मि","हन्ता","हन्तारौ","हन्तारः","हन्तासि","दाता","दातारौ","दातारः","भविता","भवितारौ","भवितारः","भवितासि","भवितास्मः","भवितास्मि","वक्ता","वक्तारौ","वक्तारः","भोक्ता","भोक्तारौ","भोक्तारः","द्रष्टा","स्रष्टा","वेत्ता","वेत्तासि","जाता","जातासि","जातास्मि","मातासि","जनिता","जनितासि"].into_iter().collect())
}
fn kim_indef_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^(?:कः|किम्|कम्|का|काम्|केन|कया|कस्मै|कस्यै|कस्मात्|कस्याः|कस्य|कस्मिन्|कस्याम्|के|कौ|काः|कानि|कति|कदा|कथम्|कुतः|कुत्र|क्व)$").unwrap())
}
fn blocked_61182_obliques() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| ["गवा","गवे","गोभिः","गोभ्यः","गोसु","गोः","शुना","शुने","शुनः","शुनि","श्वभिः","श्वभ्यः","येभ्यः","तेभ्यः","केभ्यः","येषु","तेषु","केषु","येषाम्","तेषाम्","केषाम्","राज्ञा","राज्ञे","राज्ञः","राज्ञि","राजभिः","राजभ्यः","राजसु"].into_iter().collect())
}
fn unambiguous_main_clause_verbs() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| ["कृधि","कृणुहि","कृणु","कृणुत","कृण्मसि","दध्मसि","वृहामसि","नाशयामसि","वदामसि","चरामसि","खनामसि","हरामसि","ह्वयामसि","यजामसि","जयामसि","अजामसि","जम्भयामसि","नयामसि","सुवामसि","गमामसि","भरामसि","सृजामसि","ददामसि","पश्यामसि","हुवे","ईडे","ईमहे","हवामहे","शाशद्महे","जीगीमहे","क्षदामहे","शिशीमहे","मृज्महे","हृयामहे","पातु","हन्तु","अवतु","रक्षतु","दधातु","ददातु","भवतु","नयतु","करोतु","गच्छतु","तिष्ठतु","अस्तु","सन्तु","स्याम","स्यात्","स्युः","असि","अस्मि","अस्ति","सन्ति","देहि","धेहि","जहि","एहि","याहि","पाहि","मत्स्व","जुषस्व","पवस्व","मादयस्व","हिंसिषम्","भिनद्मि","ह्वयामि","ब्रवीमि","वदामि","ददामि","दधामि","करोमि","कृणोमि","नय","वह","भव","भर","दह","सृज","यच्छ","रक्ष","पाताम्","तपताम्","शुष्यताम्","कल्पयाति","जयाति","नयाति","शमयाति","जनयाति","धारयाति","वर्धयाति","यावयाति","नयताम्","गमन्तु","आसते","विशन्ते","गच्छन्ते","सुण्वन्ति","मिनन्ति","तिरन्ति","बभूव"].into_iter().collect())
}
fn main_verb_subord_triggers() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| {
        let mut h = yad_relative_set().clone();
        for x in ["हि","नेत्","चेत्","कुवित्","नहि","च","वा"] { h.insert(x); }
        h
    })
}
fn gati_next_noun_exempt() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| ["हविः","महि","बर्हि","अधि","नहि","वस्तु","वास्तु","केतु","हेतु","सेतु","क्रतु","ऋतु","धातु","जन्तु","तन्तु","शत्रु","पशु","मधु","मनु","तनु","धनु","भानु","सानु","सूनु","धेनु","वसु","दस्यु","आयु","वायु","मन्यु","मृत्यु","इषु","पृथु","मृदु","आशु","पुरु","उरु","गुरु","लघु","बहु","द्वे","स्वे","ह्वे","अश्व","विश्व","सर्व","ह्रस्व","द्वेषांसि","वासांसि","शिरः","मनः","तमः","नमः","यशः","वचः","तेजः","ओजः","सहः","महः","रथः","ताम्","याम्","माम्","वाम्","गाम्","द्याम्","स्वाम्","काम्","ऊर्ध्वम्","देवताम्","जनताम्"].into_iter().collect())
}
fn resumptive_tad_bridge_set() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| { let mut h = particle_p0_set().clone(); for x in ["किल","खलु","स्म","नाम","नूनम्","तु","अस्य","अस्मात्","अस्मिन्","अस्मै","एनम्","एनाम्","एतत्"] { h.insert(x);} h })
}
fn appositive_tad_set() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| ["सः","सा","तम्","ताम्","ते","ताः","तानि","तेन","तया"].into_iter().collect())
}
fn sandhi_leak_exact() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| ["टे","ट्वा","ट्वया","टत्","ट्वम्","टम्","टाः","टा","टान्","टः","णः","ष्मा","ष्म","षु","र्ते","ष्ठ","ष्ठात्","ष्वा","ष्य","ष्या","ष्यत","ष्याम","ष्यामि","ष्यतु","षेदुः","ष्परत्"].into_iter().collect())
}
fn sandhi_leak_prefixes() -> &'static [&'static str] {
    static S: [&str; 38] = ["णय","णुद","षीद","ष्कभ","ष्कन्द","ष्ट्या","ष्यन्द","ष्वज","छिर","छिव","छची","छपथ","छुक्र","छुक","छत","छप्त","छ्वक","छशी","छिथ","छकध","छुन्ध","छ्यै","छिल","छ्रे","छरद","छृत","छ्लि","छलूल","छक्न","छेव","छिष","र्ष","ण्या","ट्वा","टे","षीद","ष्पर","छृण"];
    &S
}
fn sandhi_leak_safe() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| ["छन्दः","छन्दसा","छन्दसि","छन्दांसि","छन्दोभिः","छन्दःसु","छदिः","छर्दिसः","छर्दिः","छविः"].into_iter().collect())
}
fn nonvoc_8119_endings() -> &'static [&'static str] {
    static S: [&str; 31] = ["ति","न्ति","न्ते","सि","मि","मः","तु","न्तु","ताम्","मसि","आमि","आसि","अत्","आत्","ईत्","उः","अम्","आम्","ईम्","ऊम्","एभ्यः","आभ्यः","एभिः","आभिः","आनाम्","स्य","आयाः","आनि","ईनि","ऊनि","ऐः"];
    &S
}
fn nonvoc_61198_exact() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| ["सप्त","अष्टौ","नैके","नैक","धेके","दिशि","पुंसु","अप्सु","अवाक्","प्रत्यङ्","व्य","व","इ","पु","छ्या","गर्प्","उद","उभि","तट्","कीर्","हर्","अरु"].into_iter().collect())
}
fn nonvoc_61198_endings() -> &'static [&'static str] {
    static S: [&str; 30] = ["ति","न्ति","न्ते","सि","मि","मः","तु","न्तु","ताम्","ाम्","ीम्","ूम्","ेभ्यः","ाभ्यः","ेभिः","ाभिः","ानाम्","ाणाम्","स्य","ायाः","ानि","ाणि","ीनि","ीणि","ूनि","ूणि","ेषु","ासु","िषु","ुषु"];
    &S
}

fn same_clause_preceding_words(flat: &[(String, crate::sanskrit::accent::reconciler::PadapathaItem)], idx_it: usize, window: usize) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    let mut k: isize = idx_it as isize - 1;
    let limit = if idx_it > window { idx_it - window } else { 0 } as isize;
    while k >= limit && k >= 0 {
        let ku = k as usize;
        let prev_it = &flat[ku].1;
        let prev_bare = strip_marks_for_probe(&prev_it.r#ref);
        let prev_prov = prev_it.prov.clone();
        if upasarga_bare_set().contains(prev_bare.as_str()) || prev_bare == "निः" || prev_bare == "दुः" {
            words.push(prev_bare.clone()); k -= 1; continue;
        }
        if prev_bare == "ते" && (prev_prov.contains("८.१.१८") || !re_svara_mark().is_match(&prev_it.r#ref)) {
            words.push(prev_bare.clone()); k -= 1; continue;
        }
        if re_finite_verb_prov().is_match(&prev_prov) { break; }
        if prev_bare == "वेद" && re_svara_mark().is_match(&prev_it.r#ref) && !prev_prov.contains("आमन्त्रित") { break; }
        if clause_boundary_set().contains(prev_bare.as_str()) {
            // embedded nominal quotation label `य᳓त् X इ᳓ति आख्याय᳓न्ते`
            if prev_bare == "इति" && (idx_it as isize - k) <= 3 {
                let mut m: isize = k - 1;
                let mut found_yad = false;
                let inner_limit = std::cmp::max(limit, k-5);
                while m >= inner_limit {
                    let mb = strip_marks_for_probe(&flat[m as usize].1.r#ref);
                    let mp = flat[m as usize].1.prov.clone();
                    if re_finite_verb_prov().is_match(&mp) || clause_boundary_set().contains(mb.as_str()) { break; }
                    if yad_relative_set().contains(mb.as_str()) { found_yad = true; break; }
                    m -= 1;
                }
                if found_yad { words.push(prev_bare.clone()); k -= 1; continue; }
            }
            if ["तत्र","ते","तेषु","तस्मिन्","तस्याम्"].contains(&prev_bare.as_str()) {
                let mut m: isize = k - 1;
                let mut found_inner_yad = false;
                while m >= limit {
                    let mb = strip_marks_for_probe(&flat[m as usize].1.r#ref);
                    let mp = flat[m as usize].1.prov.clone();
                    if re_finite_verb_prov().is_match(&mp) || ["इति","अथ","तथा","तदा"].contains(&mb.as_str()) { break; }
                    if prev_bare == "तत्र" && (mb == "यत्र" || mb == "यत्रा") { break; }
                    if yad_relative_set().contains(mb.as_str()) {
                        if prev_bare == "तत्र" || ["यथा","यदा","यदि","यावत्"].contains(&mb.as_str()) { found_inner_yad = true; }
                        break;
                    }
                    if clause_boundary_set().contains(mb.as_str()) && !["तत्र","ते","तेषु","तस्मिन्","तस्याम्"].contains(&mb.as_str()) { break; }
                    m -= 1;
                }
                if found_inner_yad { words.push(prev_bare.clone()); k -= 1; continue; }
            }
            if ["तत्","तद्","ततः","तम्"].contains(&prev_bare.as_str()) || appositive_tad_set().contains(prev_bare.as_str()) {
                let mut m: isize = k - 1;
                let mut hops = 0;
                while m >= limit && hops < 3 && resumptive_tad_bridge_set().contains(strip_marks_for_probe(&flat[m as usize].1.r#ref).as_str()) {
                    if re_finite_verb_prov().is_match(&flat[m as usize].1.prov) { break; }
                    m -= 1; hops += 1;
                }
                if m >= limit {
                    let lead = strip_marks_for_probe(&flat[m as usize].1.r#ref);
                    if yad_relative_set().contains(lead.as_str()) {
                        let cond = (prev_bare == "ततः" && lead != "यतः")
                            || ((prev_bare == "तत्" || prev_bare == "तद्" || prev_bare == "तम्") && !(m == k-1 && (lead=="यत्" || lead=="यद्") && (prev_bare=="तत्" || prev_bare=="तद्")))
                            || (appositive_tad_set().contains(prev_bare.as_str()) && (m < k-1 || (idx_it as isize - k) >= 3));
                        if cond { words.push(prev_bare.clone()); k -= 1; continue; }
                    }
                }
            }
            break;
        }
        // Skip indefinite relative phrases like `य᳓त् कि᳓म् चि᳓त्` / `यः᳓ क᳓श् चन᳓` / `य᳓त् कि᳓ञ् च`,
        // unless a correlative `तत्`/`तद्` immediately follows the verb.
        let has_following_correlative = idx_it + 1 < flat.len() && {
            let nb = strip_marks_for_probe(&flat[idx_it+1].1.r#ref);
            ["तत्","तद्","सः","सा"].contains(&nb.as_str())
        };
        if !has_following_correlative && yad_relative_set().contains(prev_bare.as_str()) {
            let mut indef = false;
            for m in (ku + 1)..std::cmp::min(idx_it, ku + 3) {
                let mb = strip_marks_for_probe(&flat[m].1.r#ref);
                if mb == "चित्" || mb == "चन" { indef = true; break; }
            }
            if !indef && ku + 2 < idx_it {
                let b1 = strip_marks_for_probe(&flat[ku + 1].1.r#ref);
                let b2 = strip_marks_for_probe(&flat[ku + 2].1.r#ref);
                if kim_indef_re().is_match(&b1) && b2 == "च" { indef = true; }
            }
            if indef { k -= 1; continue; }
        }
        words.push(prev_bare);
        k -= 1;
    }
    words
}
pub fn audit_padapatha_markdown_with_options(
    markdown_text: &str,
    path: &str,
    paired_vp_text: Option<&str>,
    include_validator_issues: bool,
    include_reconciler_diffs: bool,
    is_ekagnikandam: Option<bool>,
    counter: Option<&dyn CounterLike>,
    summary_include_substring: Option<&str>,
) -> (Vec<AuditFinding>, usize) {
    let mut findings: Vec<AuditFinding> = Vec::new();
    let blocks = extract_canonical_padapatha_blocks(markdown_text, paired_vp_text, summary_include_substring);

    if include_validator_issues {
        if summary_include_substring.is_some() {
            for blk in &blocks {
                let val_issues = super::validator::validate_padapatha_block(
                    &blk.pp_summary,
                    &blk.pp_body,
                    &blk.mula,
                    "",
                    None,
                    true,
                    true,
                    true,
                    true,
                    false,
                    false,
                    true,
                    true,
                    false,
                    true,
                    true,
                    true,
                    true,
                    Some(&super::kosha::is_vidyut_simplex_tinanta),
                    Some(&super::kosha::nominal_tin_homograph_check),
                );
                for iss in val_issues {
                    findings.push(AuditFinding {
                        category: "validator_issue".into(),
                        path: path.to_string(),
                        line: if iss.line.is_empty() { iss.kind.clone() } else { iss.line },
                        detail: format!("{}: {}", iss.kind, iss.message),
                    });
                }
            }
        } else {
            let val_issues = if let Some(vp_txt) = paired_vp_text {
                super::validator::validate_paired_vp_and_tk_auto(vp_txt, markdown_text)
            } else {
                super::validator::validate_accented_markdown_auto(markdown_text)
            };
            for iss in val_issues {
                findings.push(AuditFinding {
                    category: "validator_issue".into(),
                    path: path.to_string(),
                    line: if iss.line.is_empty() { iss.kind.clone() } else { iss.line },
                    detail: format!("{}: {}", iss.kind, iss.message),
                });
            }
        }
    }

    if include_reconciler_diffs {
        let empty = HashSet::new();
        if let Some(vp_txt) = paired_vp_text {
            let (new_vp, logs) = super::reconciler::reconcile_vprastuti_and_tiikaa_texts(
                vp_txt,
                markdown_text,
                &empty,
                true,
            );
            if new_vp != vp_txt {
                findings.push(AuditFinding {
                    category: "reconciler_diff".into(),
                    path: path.to_string(),
                    line: format!("{} VP ops", logs.len()),
                    detail: logs.into_iter().take(3).collect::<Vec<_>>().join("; "),
                });
            }
        } else if markdown_text.contains("विश्वास-प्रस्तुतिः") {
            let (new_md, logs) = super::reconciler::reconcile_markdown_blocks(
                markdown_text,
                &empty,
                true,
                None,
                true,
                true,
                false,
                false,
                1,
            );
            if new_md != markdown_text {
                findings.push(AuditFinding {
                    category: "reconciler_diff".into(),
                    path: path.to_string(),
                    line: format!("{} inline VP ops", logs.len()),
                    detail: logs.into_iter().take(3).collect::<Vec<_>>().join("; "),
                });
            }
        }
    }

    let (heur_findings, n_blocks) = audit_padapatha_markdown(
        markdown_text,
        path,
        paired_vp_text,
        is_ekagnikandam,
        counter,
        summary_include_substring,
    );
    findings.extend(heur_findings);
    (findings, n_blocks)
}

pub fn audit_padapatha_markdown(
    markdown_text: &str,
    path: &str,
    paired_vp_text: Option<&str>,
    is_ekagnikandam: Option<bool>,
    counter: Option<&dyn CounterLike>,
    summary_include_substring: Option<&str>,
) -> (Vec<AuditFinding>, usize) {
    let mut findings: Vec<AuditFinding> = Vec::new();
    let blocks = extract_canonical_padapatha_blocks(markdown_text, paired_vp_text, summary_include_substring);

    // validator/reconciler orchestration is done by the Python shell seam (see auditor.py).

    let norm_path = path.replace('\\', "/");
    let check_ek = is_ekagnikandam.unwrap_or_else(|| norm_path.contains("/ekAgnikANDam/") || norm_path.starts_with("ekAgnikANDam/"));
    if !blocks.is_empty() && paired_vp_text.is_some() && check_ek && has_external_ek_vp_include(paired_vp_text.unwrap()) {
        for blk in &blocks {
            findings.push(AuditFinding { category: "redundant_ek_external_padapatha".into(), path: path.to_string(), line: blk.pp_summary.clone(), detail: "ekAgnikANDam VP js_includes external mantra; move TIkA to target and remove yAntrika pada-pATha".into() });
        }
    }

    for blk in &blocks {
        let inh_src = get_inherited_padapatha_source(&blk.pp_body);
        let has_inherited_note = inh_src.is_some();
        if let Some(src) = inh_src.as_ref() {
            if !Regex::new(r"\d").unwrap().is_match(src) {
                findings.push(AuditFinding { category: "bare_inherited_padapatha_ref".into(), path: path.to_string(), line: format!("(Non-differing pada-s from the almost identical {})", src), detail: "Inherited padapāṭha reference must include finer location (e.g. TS-5.6.1, VS-M-12.56, AV-1.7.7), not a bare corpus name".into() });
            }
        }
        let pp_lines: Vec<String> = blk.pp_body.lines().map(|l| l.trim().to_string()).filter(|l| l.starts_with("- ")).collect();
        let parsed: Vec<(String, Vec<crate::sanskrit::accent::reconciler::PadapathaItem>)> = pp_lines.iter().map(|ln| (ln.clone(), parse_padapatha_items(ln))).collect();
        let flat: Vec<(String, crate::sanskrit::accent::reconciler::PadapathaItem)> = parsed.iter().filter_map(|(ln, its)| its.first().map(|it| (ln.clone(), it.clone()))).collect();

        let mula_us = if blk.mula.is_empty() { String::new() } else { to_us(&blk.mula) };
        let mula_has_accents = mula_us.contains(US_UDATTA) || mula_us.contains(US_SVARITA) || mula_us.contains('\u{1CD8}');
        let mula_compact: String = sanscript::accent::strip_accents(&blk.mula)
            .chars()
            .filter(|c| !c.is_whitespace() && !matches!(c, '।' | '॥' | ',' | ';' | '|' | '-' | '\u{200C}' | '\u{200D}'))
            .collect();
        let block_bares: HashSet<String> = flat.iter().map(|(_, it)| strip_marks_for_probe(&it.r#ref)).collect();
        let comm_all_text = blk.commentaries.values().cloned().collect::<Vec<_>>().join("\n");
        let vp_plain = strip_marks_for_probe(&Regex::new(r"\+\+\+.*?\+\+\+").unwrap().replace_all(&blk.vp, " ").to_string());

        // 0. Halanta-trailing accent marks in VP (e.g. म्॑, न्॑, म्॒, न्᳓ — invalid placement; must attach to vowel)
        if !blk.vp.is_empty() && re_halanta_accent().is_match(&blk.vp) {
            let vp_nocode = Regex::new(r"`[^`]*`").unwrap().replace_all(&blk.vp, "");
            if let Some(m) = re_halanta_accent().find(&vp_nocode) {
                let s = vp_nocode[..m.start()].char_indices().rev().nth(8).map(|(i, _)| i).unwrap_or(0);
                let e = vp_nocode[m.end()..].char_indices().nth(8).map(|(i, _)| m.end() + i).unwrap_or(vp_nocode.len());
                findings.push(AuditFinding {
                    category: "halanta_accent_mark".into(),
                    path: path.to_string(),
                    line: vp_nocode[s..e].trim().replace('\n', " "),
                    detail: "accent mark placed after halanta (्[॒॑᳓᳙]) in विश्वास-प्रस्तुतिः; move to preceding vowel via sanscript::accent::add_dependent_accents".into(),
                });
            }
        }

        for (idx_it, (ln, it)) in flat.iter().enumerate() {
            let prov = it.prov.clone();
            if has_inherited_note && prov.is_empty() { continue; }
            let trimmed_prov = prov.trim();
            if trimmed_prov.is_empty()
                || matches!(
                    trimmed_prov,
                    "मूल-पाठः"
                        | "आरण्यक-पाठः"
                        | "शाखा-पाठः"
                        | "पाठान्तरम्"
                        | "मूल-पाठः (अनाम्नातम्)"
                        | "आरण्यक-पाठः (अनाम्नातम्)"
                )
            {
                findings.push(AuditFinding {
                    category: "bare_mula_provenance".into(),
                    path: path.to_string(),
                    line: ln.clone(),
                    detail: "पद-पाठः bullet lacks vyākaraṇa/corpus/lexicon justification (bare or मूल-पाठः only)".into(),
                });
            }
            let ar = it.ar.clone();
            let rref = it.r#ref.clone();
            let is_arrow = it.vyat;

            // 1. Commentator attribution checks
            if !prov.is_empty() && !prov.contains('"') && !prov.contains('“') && !prov.contains("मते") {
                for dm in re_dash_comm().captures_iter(&prov).flatten() {
                    let cited = dm.get(1).unwrap().as_str();
                    let needed = needed_commentators(cited);
                    let present: Vec<String> = needed.iter().filter(|c| blk.commentaries.contains_key(*c)).cloned().collect();
                    if present.len() < needed.len() {
                        findings.push(AuditFinding { category: "commentator_missing_block".into(), path: path.to_string(), line: ln.clone(), detail: format!("cited={}, local={:?}", cited, blk.commentaries.keys().collect::<Vec<_>>()) });
                        continue;
                    }
                    let combined = needed.iter().filter_map(|c| blk.commentaries.get(c)).cloned().collect::<Vec<_>>().join("\n");
                    let combined = Regex::new(r"स्वरू\S*").unwrap().replace_all(&combined, "").to_string();
                    let probes = stem_probes(&ar, &rref);
                    let sents: Vec<&str> = Regex::new(r"[।॥\n]+").unwrap().split(&combined).collect();
                    let matched: Vec<String> = sents.iter().filter(|s| probes.iter().any(|p| s.contains(p.as_str()))).map(|s| s.trim().to_string()).collect();
                    if !matched.iter().any(|s| re_strict_comm_svara().is_match(s)) {
                        findings.push(AuditFinding { category: "commentator_unstated_svara".into(), path: path.to_string(), line: ln.clone(), detail: format!("cited={}, probes={:?}", cited, probes.iter().take(2).collect::<Vec<_>>()) });
                    }
                }
            }

            // 2. 8.2.4 svarita placement
            if prov.contains("८.२.४") && rref.contains(US_SVARITA) {
                // find segment before svarita
                let re_seg = Regex::new(&format!(r"([^\s{}{}\-]*){}", US_UDATTA, US_SVARITA, US_SVARITA)).unwrap();
                if let Some(m) = re_seg.captures(&rref) {
                    let seg = m.get(1).map(|x| x.as_str()).unwrap_or("");
                    let has_yan = Regex::new(r"[यवरल][ािीुूृॄेैोौँंः]*$").unwrap().is_match(seg);
                    if !has_yan {
                        findings.push(AuditFinding { category: "svarita_824_placement".into(), path: path.to_string(), line: ln.clone(), detail: format!("svarita_seg={}", seg) });
                    }
                }
            }

            // 3. False dual-udatta / ekadesha boundary
            let ar_accent_count = ar.chars().filter(|c| *c == US_UDATTA || *c == US_SVARITA).count();
            if is_arrow && ar_accent_count >= 2 {
                let cur_bare = strip_marks_for_probe(&rref);
                if idx_it + 1 < flat.len() {
                    let nxt = &flat[idx_it+1].1;
                    let nxt_bare = strip_marks_for_probe(&nxt.r#ref);
                    let nxt_starts_vowel = nxt_bare.chars().next().map(|c| "अआइईउऊऋॠएऐओऔ".contains(c)).unwrap_or(false);
                    if !cur_bare.is_empty() && !cur_bare.ends_with('्') && nxt_starts_vowel && !re_svara_mark().is_match(&nxt.ar) {
                        findings.push(AuditFinding { category: "ekadesha_multi_accent_ar".into(), path: path.to_string(), line: ln.clone(), detail: format!("next={}->{}", nxt.ar, nxt.r#ref) });
                    }
                }
            }

            // 4a. Non-initial 6.1.198 vocative
            let prev_prov = if idx_it > 0 { flat[idx_it-1].1.prov.clone() } else { String::new() };
            let has_8172_after_init_voc = prov.contains("८.१.७२") && idx_it > 0 && (prev_prov.contains("६.१.१९८") || prev_prov.contains("पादादि"));
            let mut at_voc_boundary = idx_it == 0;
            if idx_it > 0 && has_svara_mark(&rref) && (prov.contains("६.१.१९८") || FRegex::new(r"(?<!अ)पादादावामन्त्रित").unwrap().is_match(&prov).unwrap_or(false)) && !has_8172_after_init_voc {
                let bare_w = strip_marks_for_probe(&rref);
                let stem = if bare_w.chars().count() >= 4 { bare_w.chars().take(bare_w.chars().count()-1).collect::<String>() } else { bare_w.clone() };
                let src_bare = sanscript::accent::strip_accents(&format!("{}\n{}", blk.mula, blk.vp));
                let stem_probe: String = stem.chars().take(4.min(stem.chars().count())).collect();
                let prev_bare_voc = strip_marks_for_probe(&flat[idx_it-1].1.r#ref);
                at_voc_boundary = prev_bare_voc == "आह" || prev_bare_voc == "उवाच" || prev_bare_voc == "आहुः" || prev_bare_voc == "इति" || (!stem_probe.is_empty() && Regex::new(&format!(r"(?:^|[।॥\n]\s*){}", regex::escape(&stem_probe))).unwrap().is_match(&src_bare));
                if !at_voc_boundary {
                    findings.push(AuditFinding { category: "non_initial_61198_vocative".into(), path: path.to_string(), line: ln.clone(), detail: format!("idx={}", idx_it) });
                }
            }

            // 4b. Possible missed vocative
            if has_svara_mark(&rref) {
                let bare_w = strip_marks_for_probe(&rref);
                let bare_syls = syllables_with_marks(&bare_w).0;
                let mut stem = Regex::new(r"(?:ः|म्|न्)$").unwrap().replace(&bare_w, "").to_string();
                if bare_syls.len() >= 3 {
                    if stem == bare_w && bare_w.chars().count() > 3 {
                        let mut chars: Vec<char> = bare_w.chars().collect();
                        chars.pop();
                        stem = chars.into_iter().collect::<String>().trim_end_matches('्').to_string();
                    }
                }
                let unaccented_in_source = (is_arrow && !has_svara_mark(&ar))
                    || (!is_arrow && idx_it > 0 && !bare_w.is_empty() && blk.vp.contains(&format!("[[{}|{}]]", bare_w, rref.trim_matches('*').trim())))
                    || (!is_arrow && idx_it > 0 && mula_has_accents && !stem.is_empty() && {
                        let re_un = FRegex::new(&format!(r"{}[^\s{}{}᳘]*(?:\s|[।॥]|$)", regex::escape(&stem), US_UDATTA, US_SVARITA)).unwrap();
                        let re_acc = FRegex::new(&format!(r"{}[^\s]*[{}{}᳘]", regex::escape(&stem), US_UDATTA, US_SVARITA)).unwrap();
                        re_un.is_match(&mula_us).unwrap_or(false) && !re_acc.is_match(&mula_us).unwrap_or(false)
                    });
                let has_voc_prov = prov.contains("आमन्त्रित") || prov.contains("६.१.१९८") || prov.contains("८.१.१९");
                if unaccented_in_source && bare_syls.len() >= 2 && stem.chars().count() >= 2 && bare_w != "स्वाहा" && bare_w != "स्वधा" && bare_w != "वषट्" && bare_w != "नमः" && bare_w != "स्वस्ति" && (!has_voc_prov || (is_arrow && !at_voc_boundary)) {
                    let stem_probe = if stem.chars().count() >= 4 { stem.chars().take(stem.chars().count()-1).collect::<String>() } else { stem.clone() };
                    let hay = format!("{}\n{}", comm_all_text, blk.vp);
                    let pat = format!(r#"(?:(?:^|[\s"'‘“(।॥])हे\s+{}|(?:^|[\s"'‘“(।॥]){}[^\s\[\]]*(?<!\[)!(?!\]))"#, regex::escape(&stem_probe), regex::escape(&stem));
                    if FRegex::new(&pat).map(|r| r.is_match(&hay).unwrap_or(false)).unwrap_or(false) {
                        findings.push(AuditFinding { category: "possible_missed_vocative".into(), path: path.to_string(), line: ln.clone(), detail: format!("stem={}", stem) });
                    }
                }
            }

            // 5. MW-only arrow
            if is_arrow && !re_corpus_count_tag().is_match(&prov) && !re_sutra_ref().is_match(&prov) {
                findings.push(AuditFinding { category: "mw_only_arrow".into(), path: path.to_string(), line: ln.clone(), detail: String::new() });
            }

            // 5b. Lexicon-only non-arrow bullet (e.g. `- वा᳓सात्यौ (*MW*)`):
            // A dictionary lookup alone is not a grammatical derivation (vyutpatti).
            if !is_arrow
                && !prov.is_empty()
                && !re_corpus_count_tag().is_match(&prov)
                && !re_sutra_ref().is_match(&prov)
                && (prov.contains("*MW*")
                    || prov.contains("*Whitney*")
                    || prov.contains("*Lanman*")
                    || prov.contains("*Macdonell*")
                    || prov.contains("*Böhtlingk*"))
                && !prov.contains("सन्दिग्ध")
                && !prov.contains("उत्तरपद")
                && !prov.contains("अनाम्नात")
                && !prov.contains("भास्कर")
                && !prov.contains("सायण")
                && !prov.contains("हरदत्त")
                && !prov.contains("उवट")
                && !prov.contains("महीधर")
            {
                let hint = if idx_it == 0 && has_svara_mark(&rref) {
                    "lexicon tag alone is not a derivation; check पादादावामन्त्रितम् पा॰ ६.१.१९८ or समास/कृत्/तद्धित sūtra"
                } else {
                    "lexicon tag alone is not a derivation; cite Pāṇinian/Uṇādi/Phiṭ sūtra or corpus attestation"
                };
                findings.push(AuditFinding {
                    category: "lexicon_only_no_derivation".into(),
                    path: path.to_string(),
                    line: ln.clone(),
                    detail: hint.to_string(),
                });
            }

            // 6. Mula svarita misread
            if is_arrow && mula_us.contains(US_SVARITA) && ar.contains(US_UDATTA) && !ar.contains(US_SVARITA) {
                let bare_ar = strip_marks_for_probe(&ar);
                if bare_ar.chars().count() >= 3 {
                    let probe: String = bare_ar.chars().take(3).collect();
                    let pat = format!(r"{}[^\s]*{}", regex::escape(&probe), US_SVARITA);
                    if Regex::new(&pat).map(|r| r.is_match(&mula_us)).unwrap_or(false) {
                        findings.push(AuditFinding { category: "mula_svarita_misread".into(), path: path.to_string(), line: ln.clone(), detail: String::new() });
                    }
                }
            }

            // 7. False compound candidate
            if rref.contains('-') {
                let parts: Vec<&str> = rref.splitn(2,'-').collect();
                let p0_bare = strip_marks_for_probe(parts[0]);
                let p1_bare = if parts.len()>1 { strip_marks_for_probe(parts[1]) } else { String::new() };
                let p1_probe = if p1_bare.chars().count() >= 4 { p1_bare.chars().take(p1_bare.chars().count()-1).collect::<String>() } else { p1_bare.clone() };
                let p0_root = Regex::new(r"[ःम्न्]$").unwrap().replace(&p0_bare, "").to_string();
                let p0_tail = if p0_root.chars().count() >= 2 {
                    let mut itc = p0_root.chars();
                    let first = itc.next().unwrap();
                    if "अआइईउऊऋएऐओऔ".contains(first) { itc.collect::<String>() } else { String::new() }
                } else { String::new() };
                let vp_tokens: Vec<&str> = vp_plain.split_whitespace().collect();
                let p1_probe3: String = p1_probe.chars().take(3).collect();
                let p1_probe4: String = p1_probe.chars().take(4.min(p1_probe.chars().count())).collect();
                let has_concat_tok = p0_root.chars().count() >= 2 && p1_probe.chars().count() >= 2 && vp_tokens.iter().any(|tok| {
                    if let Some(pos) = tok.find(&p0_root) {
                        let after = pos + p0_root.len();
                        // Python: tok[max(0, tok.find(p0_root) + len(p0_root) - 1) :] contains p1_probe[:4]
                        // approximate by taking from one char before end of p0_root
                        let start = tok[..after].char_indices().rev().nth(1).map(|(i,_)| i).unwrap_or(0);
                        let tail = tok.get(start..).unwrap_or("");
                        let p1p4: String = p1_probe.chars().take(4).collect();
                        if tail.contains(&p1p4) { return true; }
                    }
                    if !p0_tail.is_empty() && !p1_probe3.is_empty() {
                        let pat = format!(r"[ािीुूृेैोौ]{}.{{0,2}}{}", regex::escape(&p0_tail), regex::escape(&p1_probe3));
                        if Regex::new(&pat).map(|r| r.is_match(tok)).unwrap_or(false) { return true; }
                    }
                    false
                });
                let vp_spaced = !has_concat_tok && !p0_bare.is_empty() && !p1_probe.is_empty() && p0_bare.chars().count() >= 2 && p1_probe.chars().count() >= 2 && Regex::new(&format!(r"(?:^|\s){}\s+{}", regex::escape(&p0_bare), regex::escape(&p1_probe))).unwrap().is_match(&vp_plain);
                let suspicious_p0 = is_arrow && (re_inflected_p0_endings().is_match(&p0_bare).unwrap_or(false) || particle_p0_set().contains(p0_bare.as_str()));
                if vp_spaced || suspicious_p0 {
                    findings.push(AuditFinding { category: "false_compound_candidate".into(), path: path.to_string(), line: ln.clone(), detail: format!("vp_spaced={}, p0={}", vp_spaced, p0_bare) });
                }
            }

            // 8. Provenance guards
            let new_tok = rref.trim_matches('*').trim().to_string();
            let old_tok = ar.trim_matches('*').trim().to_string();
            let new_bare = strip_marks_for_probe(&new_tok);
            let recent_bare: Vec<String> = (idx_it.saturating_sub(3)..idx_it).map(|k| strip_marks_for_probe(&flat[k].1.r#ref)).collect();
            let block_preceding_bare: Vec<String> = (0..idx_it).map(|k| strip_marks_for_probe(&flat[k].1.r#ref)).collect();
            let clause_bare = same_clause_preceding_words(&flat, idx_it, 16);
            let prev_bare = if idx_it > 0 { strip_marks_for_probe(&flat[idx_it-1].1.r#ref) } else { String::new() };
            let next_ref = if idx_it + 1 < flat.len() { flat[idx_it+1].1.r#ref.clone() } else { String::new() };
            let next_bare = if next_ref.is_empty() { String::new() } else { strip_marks_for_probe(&next_ref) };
            let next_accented = !next_ref.is_empty() && has_svara_mark(&next_ref);
            let prev_prov_gati = if idx_it > 0 { flat[idx_it-1].1.prov.clone() } else { String::new() };

            if new_bare == "हिंसीः" && has_svara_mark(&new_tok) {
                if prov.contains("*SB-M*-15") || prov.contains("*SB-K*-32") || (recent_bare.iter().any(|x| x=="मा") && (prov.contains("८.१.६६") || !re_sutra_ref().is_match(&prov))) {
                    findings.push(AuditFinding { category: "known_false_svara_antipattern".into(), path: path.to_string(), line: ln.clone(), detail: "prohibitive मा ... हिंसीः takes पा॰ ८.१.२८ अनुदात्तम् (not *SB-M*-15/*SB-K*-32 or पा॰ ८.१.६६)".into() });
                }
            }
            // 8a. Pronoun -त् vs -म्/-न् sandhi case mismatch (e.g. phantom इमा᳓त् for इमा᳓न्, or एतत् when mūlam has एतं + consonant)
            if matches!(new_bare.as_str(), "इमात्" | "एतात्" | "अमूत्" | "एनात्") {
                findings.push(AuditFinding {
                    category: "pronoun_sandhi_case_mismatch".into(),
                    path: path.to_string(),
                    line: ln.clone(),
                    detail: format!("phantom pronoun '{}' (restore masc. acc. pl. -न्, e.g. इमा᳓न्)", new_tok),
                });
            }
            if new_bare == "एतत्" && !next_bare.is_empty() && !mula_compact.is_empty() {
                let nxt_c0 = next_bare.chars().next().unwrap_or(' ');
                if !"अआइईउऊऋॠएऐओऔ".contains(nxt_c0) {
                    let mut trimmed = next_bare.as_str();
                    for suf in ["म्", "त्", "न्", "स्", "ः", "्"] {
                        trimmed = trimmed.trim_end_matches(suf);
                    }
                    let nl: String = trimmed.chars().take(2).collect();
                    if nl.chars().count() >= 2 {
                        let bad_pat = format!(r"(?:ए|ै)त(?:ं|म्|व्ँ|य्ँ|ल्ँ){}", regex::escape(&nl));
                        let good_pat = format!(r"(?:ए|ै)त(?:त्|द्|च्|ज्|ट्|ड्|ल्|न्|द){}", regex::escape(&nl));
                        if Regex::new(&bad_pat).map(|r| r.is_match(&mula_compact)).unwrap_or(false)
                            && !Regex::new(&good_pat).map(|r| r.is_match(&mula_compact)).unwrap_or(false)
                        {
                            findings.push(AuditFinding {
                                category: "pronoun_sandhi_case_mismatch".into(),
                                path: path.to_string(),
                                line: ln.clone(),
                                detail: format!("padapāṭha has एतत् before '{}', but mūlam reads एतम्/एतं (fix to एत᳓म्)", next_bare),
                            });
                        }
                    }
                }
            }
            if new_bare.starts_with("दीप्यमान") && (Regex::new(&format!(r"दीप्य{}मान", US_UDATTA)).unwrap().is_match(&new_tok) || prov.contains("३.१.६७") || prov.contains("यक्")) {
                findings.push(AuditFinding { category: "known_false_svara_antipattern".into(), path: path.to_string(), line: ln.clone(), detail: "दीप् takes दिवादि श्यन् पा॰ ३.१.६९ (दी᳓प्यमान), not passive यक् पा॰ ३.१.६७".into() });
            }
            // kan / amredita / yad-clause / lut / 8.1.56-57 / naJ 6.2.116 / 6.1.182/175 / 8.1.72-73 / 8.1.70 / 8.1.28 inversion / phit / 6.1.193 / 8.1.66 guards
            if re_kan_prov().is_match(&prov).unwrap_or(false) && prov.contains("३.१.३") && !prov.contains("६.१.१९७") && !prov.contains("न पा॰ ३.१.३") && !prov.contains("आद्युदात्त") {
                findings.push(AuditFinding { category: "known_false_svara_antipattern".into(), path: path.to_string(), line: ln.clone(), detail: "नित् कन् suffix is ādyudātta by पा॰ ६.१.१९७ (or svārthe कः पा॰ ५.३.७० + ३.१.३), not bare कन् + पा॰ ३.१.३".into() });
            }
            if prov.contains("६.१.१९३") && !prov.contains("न पा॰ ६.१.१९३") && FRegex::new(r"(?:रप्रत्यय|अरच्|(?<![अ-औक-ह])कन्(?![अ-औक-ह])|ड्वुन्|घञ्)").unwrap().is_match(&prov).unwrap_or(false) && !Regex::new(r"(?:ल्युट्|ल्यप्|ण्वुल्|णमुल्|तसिल्|त्रल्|तल्|थाल्|असिल्|कल्|यत्|व्यत्)").unwrap().is_match(&prov) {
                findings.push(AuditFinding { category: "known_false_svara_antipattern".into(), path: path.to_string(), line: ln.clone(), detail: "पा॰ ६.१.१९३ लिति applies only to लित् suffixes (ल्युट्/ल्यप्/ण्वुल्/णमुल्/तसिल्/त्रल्/तल्/थाल्), not रप्रत्यय/अरच्/कन्/ड्वुन्/घञ्".into() });
            }
            if !has_svara_mark(&new_tok) && !prov.contains("न पा॰ ८.१.३") && re_amredita_prov().is_match(&prov).unwrap_or(false) {
                if amredita_enclitic_set().contains(new_bare.as_str()) || (new_bare == "मा" && !prov.contains("८.१.१०")) {
                    findings.push(AuditFinding { category: "known_false_svara_antipattern".into(), path: path.to_string(), line: ln.clone(), detail: format!("Enclitic '{}' uses पा॰ ८.१.१८–२३ (or पा॰ ८.१.१० for मा मा), not plain पा॰ ८.१.३ āmreḍita", new_bare) });
                } else if !new_tok.contains('-') && !recent_bare.is_empty() && recent_bare.last().unwrap() != &new_bare && !prov.contains("पूर्वकण्डिकान्त") && !prov.contains("पूर्ववाक्य") && !(recent_bare.len()>=2 && recent_bare[recent_bare.len()-1]=="वा" && recent_bare[recent_bare.len()-2]==new_bare) && re_vowel_case_tail().replace(recent_bare.last().unwrap(), "") != re_vowel_case_tail().replace(&new_bare, "") {
                    findings.push(AuditFinding { category: "known_false_svara_antipattern".into(), path: path.to_string(), line: ln.clone(), detail: format!("पा॰ ८.१.३ āmreḍita requires preceding repeated word, found '{}' before '{}'", recent_bare.last().unwrap(), new_bare) });
                }
            }
            let clause_words = &clause_bare;
            if it.vyat && prov.contains("८.१.२८") && !has_svara_mark(&new_tok) && !prov.contains("यद्") && !prov.contains("मुख्यवाक्य") && !prov.contains("८.१.६६") && !prov.contains("८.१.६४") && clause_words.iter().any(|w| yad_relative_set().contains(w.as_str())) {
                findings.push(AuditFinding { category: "known_false_svara_antipattern".into(), path: path.to_string(), line: ln.clone(), detail: "Same-clause relative यद् blocks पा॰ ८.१.२८ nighāta (keep accent via पा॰ ८.१.६६ or वै/वाव पा॰ ८.१.६४)".into() });
            }
            if prov.contains("८.१.२८") && !has_svara_mark(&new_tok) && (prov.contains("लुट्") || lut_exempt_forms().contains(new_bare.as_str()) || re_lut_finite().is_match(&new_bare)) && !prov.contains("८.१.२९") {
                findings.push(AuditFinding { category: "known_false_svara_antipattern".into(), path: path.to_string(), line: ln.clone(), detail: "लुट् (periphrastic future / -तृ) is exempt from पा॰ ८.१.२८ nighāta by पा॰ ८.१.२९ न लुट्".into() });
            }
            if prov.contains("८.१.५६") && !["यत्","यद्","हि","तु"].contains(&next_bare.as_str()) {
                findings.push(AuditFinding { category: "known_false_svara_antipattern".into(), path: path.to_string(), line: ln.clone(), detail: format!("पा॰ ८.१.५६ यद्धितुपरं छन्दसि requires immediately following यत्/हि/तु (found '{}')", next_bare) });
            }
            if prov.contains("८.१.२८") && !has_svara_mark(&new_tok) && ["चन","चित्","इव"].contains(&next_bare.as_str()) && !next_accented && !upasarga_bare_set().contains(prev_bare.as_str()) && prev_bare != "निः" && !new_bare.contains('-') && !prov.contains("८.१.५७") {
                findings.push(AuditFinding { category: "known_false_svara_antipattern".into(), path: path.to_string(), line: ln.clone(), detail: format!("Verb without preceding गति keeps accent before '{}' by पा॰ ८.१.५७", next_bare) });
            } else if prov.contains("८.१.५७") && (upasarga_bare_set().contains(prev_bare.as_str()) || prev_bare == "निः" || new_bare.contains('-')) {
                findings.push(AuditFinding { category: "known_false_svara_antipattern".into(), path: path.to_string(), line: ln.clone(), detail: format!("पा॰ ८.१.५७ applies only without preceding गति (found '{}' / '{}')", prev_bare, new_bare) });
            }
            if re_naj_62116_stems().is_match(&new_bare) && prov.contains("६.२.१७२") && !prov.contains("६.२.११६") {
                findings.push(AuditFinding { category: "known_false_svara_antipattern".into(), path: path.to_string(), line: ln.clone(), detail: "नञ् + जर/मर/मित्र/मृत bahuvrīhi takes uttarapada-ādyudātta by पा॰ ६.२.११६, not पा॰ ६.२.१७२".into() });
            }
            if (prov.contains("६.१.१६८") || prov.contains("६.१.१७१")) && has_svara_mark(&new_tok) && blocked_61182_obliques().contains(new_bare.as_str()) && !prov.contains("६.१.१८२") {
                findings.push(AuditFinding { category: "known_false_svara_antipattern".into(), path: path.to_string(), line: ln.clone(), detail: format!("'{}' blocks पा॰ ६.१.१६८/१७१ case-ending shift by पा॰ ६.१.१८२ न गोश्वन्त्साववर्ण...", new_bare) });
            }
            if prov.contains("६.१.१७४") && ["बन्ध्व","भू","धू"].iter().any(|tok| new_bare.contains(tok)) && !prov.contains("६.१.१७५") {
                findings.push(AuditFinding { category: "known_false_svara_antipattern".into(), path: path.to_string(), line: ln.clone(), detail: "ऊङ्/root stems block पा॰ ६.१.१७४ by पा॰ ६.१.१७५ नोङ्धात्वोः (taking पा॰ ८.२.४ svarita)".into() });
            }
            if !has_svara_mark(&new_tok) && prov.contains("८.१.७२") && !prov.contains("८.१.७३") {
                findings.push(AuditFinding { category: "known_false_svara_antipattern".into(), path: path.to_string(), line: ln.clone(), detail: "Unaccented co-referential vocative after initial vocative uses पा॰ ८.१.७३ / ८.१.१९, not पा॰ ८.१.७२".into() });
            }
            if has_svara_mark(&new_tok) && prov.contains("८.१.७०") && !prov.contains("कर्मप्रवचनीय") {
                findings.push(AuditFinding { category: "known_false_svara_antipattern".into(), path: path.to_string(), line: ln.clone(), detail: "पा॰ ८.१.७० गतिर्गतौ de-accents the preceding गति, never restores an accent".into() });
            }
            let prov_head_8128 = prov.split(';').next().unwrap_or(&prov);
            if has_svara_mark(&new_tok) && prov_head_8128.contains("८.१.२८") && prov_head_8128.contains("अनुदात्त") && !["अप्रवृत्त","अपवाद","निषेध","न पा॰","अभाव","शप्"].iter().any(|neg| prov_head_8128.contains(neg)) {
                findings.push(AuditFinding { category: "known_false_svara_antipattern".into(), path: path.to_string(), line: ln.clone(), detail: format!("'{}' carries an accent despite citing तिङन्तम् अनुदात्तम् पा॰ ८.१.२८", new_tok) });
            }
            if prov_head_8128.contains("फि॰ १.१") {
                let (phit_syls, phit_mks) = syllables_with_marks(&new_tok);
                if !new_tok.contains('-') && (unambiguous_main_clause_verbs().contains(new_bare.as_str()) || (phit_syls.len()>=3 && ["ामसि","ीमसि","ुमसि","ामहे","ीमहे","ुमहे","द्महे","स्महे","ावहे","ीवहे","ध्वे","सिषम्"].iter().any(|s| new_bare.ends_with(s)))) {
                    findings.push(AuditFinding { category: "known_false_svara_antipattern".into(), path: path.to_string(), line: ln.clone(), detail: format!("फि॰ १.१ (प्रातिपदिकान्तोदात्तः) misapplied to finite verb '{}'", new_tok) });
                } else {
                    let acc_pos: Vec<usize> = phit_mks.iter().enumerate().filter(|(_,mk)| !mk.is_empty()).map(|(k,_)| k).collect();
                    if phit_syls.len()>=2 && acc_pos == vec![0] {
                        findings.push(AuditFinding { category: "known_false_svara_antipattern".into(), path: path.to_string(), line: ln.clone(), detail: format!("'{}' is ādyudātta, contradicting फिषोऽन्त उदात्तः फि॰ १.१", new_tok) });
                    }
                }
            }
            if (prov.contains("८.१.६६") || (prov.contains("८.१.२८") && prov.contains("तिङन्त"))) && !prov.contains("न तिङन्त") && (new_bare=="अस्यै" || (new_bare=="अस्य" && prov.contains("८.१.२८") && (prov.contains("२.४.३२") || Regex::new(r"\*(?:RV|TS|AV|MS|SB-[KM])\*-[1-9]\d{2,}").unwrap().is_match(&prov))) || re_non_tinanta_case_tail().is_match(&new_bare) || ["शतृ","शानच्","फि॰","प्रातिपदिक"].iter().any(|k| prov.contains(k))) {
                findings.push(AuditFinding { category: "non_tinanta_8128_8166".into(), path: path.to_string(), line: ln.clone(), detail: format!("'{}' appears nominal/participle/pronoun rather than a तिङन्तम् for पा॰ ८.१.२८ / ८.१.६६", new_tok) });
            }
            if prov.contains("८.१.६६") && has_svara_mark(&new_tok) && !["८.१.२८","८.१.५९","८.१.६४","मुख्यवाक्य","अनेकाख्यात","चवायोग"].iter().any(|tok| prov.contains(tok)) {
                if it.vyat && !clause_words.iter().any(|w| yad_relative_set().contains(w.as_str())) && !clause_words.iter().any(|w| w=="च" || w=="वा") {
                    findings.push(AuditFinding { category: "known_false_svara_antipattern".into(), path: path.to_string(), line: ln.clone(), detail: "पा॰ ८.१.६६ arrow without same-clause यद्-word (preceding finite verb already closed clause)".into() });
                } else if !it.vyat && !prov.contains("पादादि") && !block_preceding_bare.iter().any(|w| yad_relative_set().contains(w.as_str()) || w.starts_with("यद") || w.starts_with("यद्") || w.starts_with("याव") || w=="च" || w=="वा") {
                    findings.push(AuditFinding { category: "non_arrow_8166_without_yad".into(), path: path.to_string(), line: ln.clone(), detail: "पा॰ ८.१.६६ cited on direct bullet with no preceding यद्-word or च/वा in this block".into() });
                }
            }

            // weak RV/AV override
            let (weak, weak_detail) = is_citation_weak_for_override(counter, &old_tok, &prov);
            if weak {
                let mentions: Vec<String> = re_tag_token().captures_iter(&prov).map(|c| c.get(1).unwrap().as_str().to_string()).collect();
                let mentioned: HashSet<String> = mentions.into_iter().collect();
                let rvav: HashSet<String> = ["RV","AV"].iter().map(|s| s.to_string()).collect();
                if is_arrow && !mentioned.is_empty() && mentioned.is_subset(&rvav) && !re_sutra_ref().is_match(&prov) && !re_dash_comm().is_match(&prov).unwrap_or(false) && !prov.contains("Weber") && !prov.contains("श्रीधरादि") && !prov.contains("मते") {
                    findings.push(AuditFinding { category: "weak_rv_av_override".into(), path: path.to_string(), line: ln.clone(), detail: weak_detail });
                }
            }

            // 9. Sandhi leak / 8119 / 61198 / unhyphenated dual-accent
            let bare_ref = strip_marks_for_probe(&new_tok);
            if !bare_ref.is_empty() && !sandhi_leak_safe().contains(bare_ref.as_str()) && !(bare_ref=="छत्" && (prov.contains("भर्त्सन") || prov.contains("निपात"))) && (sandhi_leak_exact().contains(bare_ref.as_str()) || sandhi_leak_prefixes().iter().any(|p| bare_ref.starts_with(p))) {
                findings.push(AuditFinding { category: "sandhi_leak_in_padapatha".into(), path: path.to_string(), line: ln.clone(), detail: format!("external sandhi form '{}' leaked into padapāṭha (restore unsandhied pada)", bare_ref) });
            }
            let prov_primary = prov.split(';').next().unwrap_or(&prov);
            if prov_primary.contains("८.१.१९") && !prov_primary.contains("न पा॰ ८.१.१९") && !prov_primary.contains("२.१.२") && !["सम्राट्","भगवति","आङ्गिरसि","सरस्वति","भूमि","शमि","प्रवत्वति","अरुन्धति","अदिति","अ-दिति"].contains(&bare_ref.as_str()) {
                let has_acc_8119 = has_svara_mark(&new_tok);
                let is_bad_hal = bare_ref.ends_with('्') && !bare_ref.ends_with("न्") && !bare_ref.ends_with("त्") && !bare_ref.ends_with("र्");
                let has_nonvoc_tail = nonvoc_8119_endings().iter().any(|s| bare_ref.ends_with(s)) && !bare_ref.ends_with("ान्ते");
                if has_acc_8119 || is_bad_hal || has_nonvoc_tail {
                    findings.push(AuditFinding { category: "non_vocative_8119".into(), path: path.to_string(), line: ln.clone(), detail: format!("'{}' under पा॰ ८.१.१९ is accented or has non-vocative shape", new_tok) });
                }
            }
            if prov_primary.contains("६.१.१९८") && !prov_primary.contains("न पा॰ ६.१.१९८") && !prov_primary.contains("२.१.२") && !prov_primary.contains("मते") {
                let (_syls, syl_mks_198) = syllables_with_marks(&new_tok);
                let non_initial_acc_198 = !syl_mks_198.is_empty() && syl_mks_198[0].is_empty() && syl_mks_198.iter().skip(1).any(|m| !m.is_empty());
                let has_nonvoc_198_shape = nonvoc_61198_exact().contains(bare_ref.as_str()) || (nonvoc_61198_endings().iter().any(|s| bare_ref.ends_with(s)) && !["वति","मति","शमि","भूमि","अरुन्धति","दम्पति","ान्ते","कर्मः"].iter().any(|s| bare_ref.ends_with(s)));
                if non_initial_acc_198 || has_nonvoc_198_shape {
                    findings.push(AuditFinding { category: "non_vocative_61198".into(), path: path.to_string(), line: ln.clone(), detail: format!("'{}' under पा॰ ६.१.१९८ is not ādyudātta or has non-vocative shape", new_tok) });
                }
            }
            let acc_count_new = new_tok.chars().filter(|c| *c==US_UDATTA || *c==US_SVARITA).count();
            if acc_count_new >= 2 && !new_tok.contains('-') && !prov.contains("सन्दिग्ध-विच्छेदः") && bare_ref != "वाव" && bare_ref != "नक्तोषासा" && !bare_ref.ends_with("तवै") && !bare_ref.ends_with("टवै") && !bare_ref.ends_with("धवै") {
                findings.push(AuditFinding { category: "unhyphenated_dual_accent_compound".into(), path: path.to_string(), line: ln.clone(), detail: format!("multi-accent compound '{}' lacks compound hyphen", new_tok) });
            }

            // 8.1.70 preceding-gati de-accent (arrow case): skip 3-gati chains (G1 G2 G3 V) where G2 is legitimately de-accented before following gati G3
            if idx_it > 0 && !has_svara_mark(&new_tok) && prov.contains("८.१.७०")
                && upasarga_bare_set().contains(prev_bare.as_str())
                && !upasarga_bare_set().contains(next_bare.as_str())
                && has_svara_mark(&flat[idx_it-1].1.r#ref)
                && !prev_prov_gati.contains("कर्मप्रवचनीय")
                && !prov.contains("कर्मप्रवचनीय") {
                let shown = if is_arrow { old_tok.clone() } else { new_tok.clone() };
                findings.push(AuditFinding { category: "known_false_svara_antipattern".into(), path: path.to_string(), line: ln.clone(), detail: format!("पा॰ ८.१.७० गतिर्गतौ de-accents preceding गति ('{}'), not '{}'", flat[idx_it-1].1.r#ref, shown) });
            }

            // 10. De-novo / वाक्यस्वर checks
            // 10a. accented गति + immediately following accented finite verb
            if (upasarga_bare_set().contains(bare_ref.as_str()) || bare_ref == "निः" || bare_ref == "दुः")
                && has_svara_mark(&new_tok)
                && !prov.contains("कर्मप्रवचनीय")
                && idx_it + 1 < flat.len() {
                let nxt_it = &flat[idx_it+1].1;
                let nxt_tok = nxt_it.r#ref.trim_matches('*').trim().to_string();
                let nxt_bare_g = strip_marks_for_probe(&nxt_tok);
                let nxt_prov_g = nxt_it.prov.clone();
                let noun_exempt = gati_next_noun_exempt().contains(nxt_bare_g.as_str());
                let finite_by_prov = re_finite_verb_prov().is_match(&nxt_prov_g)
                    && !["शतृ","शानच्","क्त","कृत्","प्रातिपदिक","समास","ल्युट्","तिङः पर"].iter().any(|k| nxt_prov_g.contains(k));
                let finite_by_form = re_gati_verb_finite().is_match(&nxt_bare_g)
                    && !["शतृ","शानच्","क्त","कृत्","प्रातिपदिक","समास","ल्युट्","आमन्त्रित"].iter().any(|k| nxt_prov_g.contains(k));
                if has_svara_mark(&nxt_tok) && !nxt_tok.contains('-') && !noun_exempt && (finite_by_prov || finite_by_form) {
                    let src_g = sanscript::accent::strip_accents(&format!("{}", if blk.mula.is_empty() { &blk.vp } else { &blk.mula }).trim());
                    let g_probe = if (bare_ref.ends_with('ः') || bare_ref.ends_with("म्") || bare_ref.ends_with("त्") || bare_ref.ends_with("न्")) && bare_ref.chars().count()>=2 {
                        let mut c: Vec<char> = bare_ref.chars().collect(); c.pop(); c.into_iter().collect::<String>()
                    } else { bare_ref.clone() };
                    let n_probe: String = nxt_bare_g.chars().take(4.min(nxt_bare_g.chars().count())).collect();
                    let sep_by_break = !src_g.is_empty() && !g_probe.is_empty() && !n_probe.is_empty() && Regex::new(&format!(r"{}[^\n।॥]{{0,3}}[।॥\n]\s*{}", regex::escape(&g_probe), regex::escape(&n_probe))).unwrap().is_match(&src_g);
                    if !sep_by_break {
                        findings.push(AuditFinding { category: "gati_plus_accented_verb".into(), path: path.to_string(), line: ln.clone(), detail: format!("accented गति '{}' immediately precedes accented finite verb '{}' (violates पा॰ ८.१.२८ / ८.१.७१)", new_tok, nxt_tok) });
                    }
                }
            }

            // 10b. Split गतिकृदन्त / prefixed-nominal compound
            if is_arrow && !has_svara_mark(&old_tok) && has_svara_mark(&new_tok) && upasarga_bare_set().contains(bare_ref.as_str()) && !prov.contains("कर्मप्रवचनीय") && idx_it + 1 < flat.len() {
                let nxt_it_sc = &flat[idx_it+1].1;
                let nxt_tok_sc = nxt_it_sc.r#ref.trim_matches('*').trim().to_string();
                let nxt_bare_sc = strip_marks_for_probe(&nxt_tok_sc);
                let nxt_prov_sc = nxt_it_sc.prov.clone();
                if has_svara_mark(&nxt_tok_sc) && !upasarga_bare_set().contains(nxt_bare_sc.as_str()) && !nxt_prov_sc.contains("तिङन्त") && !nxt_prov_sc.contains("८.१.२८") && !["एतत्","यत्","तत्","न","अहम्","वयम्","इति","हि","इदम्","अस्मान्","सर्वे"].contains(&nxt_bare_sc.as_str()) {
                    if ["८.१.६६","८.१.३०","८.१.३४","८.१.५६"].iter().any(|tag| nxt_prov_sc.contains(tag)) {
                        findings.push(AuditFinding { category: "gati_plus_accented_verb".into(), path: path.to_string(), line: ln.clone(), detail: format!("upasarga arrow '{} → {}' before accented subordinate verb '{}' violates पा॰ ८.१.७१ तिङि चोदात्तवति", old_tok, new_tok, nxt_tok_sc) });
                    } else {
                        let bound_re = Regex::new(r"^(?:वेशन|पारण|तरण|विदान|जिगीवा|आन[ःम्]|वेशया[म्न्]|शीर्य|स्याः|मृत[ःम्ैा]|रराण|स्तृण|छिन्न|उदर्य|वास्य|वादयाम्|रोचयाम्)|(?:उप-?विश्य|परि-?इत्य|परा-?मृश्य|विश्य|इत्य|शीर्य|ख्याय|धाय)$").unwrap();
                        let mut is_bound_krdanta = bound_re.is_match(&nxt_bare_sc) || ["ल्यप्","आम्-प्रत्यय","३.१.३५","क्तः"].iter().any(|k| nxt_prov_sc.contains(k));
                        if !is_bound_krdanta {
                            if let Some(counter) = counter {
                                let joined_cand = format!("{}-{}", bare_ref, nxt_tok_sc);
                                for cp_sc in ["TS","RV","TB","AV","SB-M","SB-K","VS-M","VS-K","MS"] {
                                    if counter.count(&joined_cand, cp_sc) > 0 { is_bound_krdanta = true; break; }
                                }
                            }
                        }
                        if is_bound_krdanta {
                            findings.push(AuditFinding { category: "split_upasarga_krdanta_compound".into(), path: path.to_string(), line: ln.clone(), detail: format!("upasarga arrow '{} → {}' before accented '{}' likely splits a single गतिकृदन्त/prefixed compound ('{}-{}', पा॰ ६.२.१३९)", old_tok, new_tok, nxt_tok_sc, bare_ref, nxt_tok_sc) });
                        }
                    }
                }
            }

            // 10b2. Split tatpuruṣa / karmadhāraya compound (unaccented bare-stem arrow X → **X́** before accented nominal Ý)
            if is_arrow && !has_svara_mark(&old_tok) && has_svara_mark(&new_tok) && idx_it + 1 < flat.len() && !mula_compact.is_empty() {
                let old_bare = strip_marks_for_probe(&old_tok);
                let skip_stems = [
                    "न","च","वा","हि","तु","उ","ह","एव","इव","अथ","अथो","इति","इह","अत्र","तत्र","यत्र",
                    "यथा","तथा","सदा","पुरा","सह","विना","तव","मम","मा","सा","या","ता","का","अह","उत","अपि",
                    "अद्य","श्वः","ह्यः","पर","अपर","कदा","यदा","तदा","नम","अध","क","कि","के","ते","मे","ये",
                    "फट्","स्वाहा","स्वधा","वषट्","खलु","नु","वै","अयम्","इदम्","तत्","यत्","सः",
                    "त्वयि","मयि","दिशि","विक्षु","सखा","अर्यमा","सुत्वा","हविषा","मन्थिना","शीर्षा","उक्था",
                ];
                let ok_halanta_stems = ["जगत्","सरित्","बृहत्","महत्","मरुत्","विद्युत्","सत्","चित्","पृषत्","दिक्","वाक्","ऋक्","षट्"];
                let inflected_tail = [
                    "ः","म्","ं","स्य","ाय","ेन","ेण","ेषु","ासु","भ्यः","भिः","ान्","ात्","े","ो","ै","ौ",
                    "ति","सि","मि","न्ति","थ","हि","स्व","न्तु","तु","ताम्","ते","से","थे","या","यै","ानि","िनि","ुनि",
                ];
                let stem_ok = old_bare.chars().count() >= 2
                    && !upasarga_bare_set().contains(old_bare.as_str())
                    && !skip_stems.contains(&old_bare.as_str())
                    && !inflected_tail.iter().any(|suf| old_bare.ends_with(suf))
                    && (!old_bare.ends_with('्') || ok_halanta_stems.contains(&old_bare.as_str()));
                if stem_ok {
                    let nxt_it_tc = &flat[idx_it+1].1;
                    let nxt_is_arrow_tc = nxt_it_tc.vyat;
                    let nxt_tok_tc = nxt_it_tc.r#ref.trim_matches('*').trim().to_string();
                    let nxt_bare_tc = strip_marks_for_probe(&nxt_tok_tc);
                    let nxt_prov_tc = nxt_it_tc.prov.clone();
                    if !nxt_is_arrow_tc
                        && has_svara_mark(&nxt_tok_tc)
                        && nxt_bare_tc.chars().count() >= 2
                        && !upasarga_bare_set().contains(nxt_bare_tc.as_str())
                        && !particle_p0_set().contains(nxt_bare_tc.as_str())
                        && !["स्वाहा","स्वधा","नमः","वषट्","तत्","यत्","इदम्","अयम्","अहम्","वयम्"].contains(&nxt_bare_tc.as_str())
                        && !["तिङन्त","८.१.२८","८.१.१८","८.१.६६"].iter().any(|k| nxt_prov_tc.contains(k))
                    {
                        let nxt_probe: String = if nxt_bare_tc.ends_with("म्") || nxt_bare_tc.ends_with("न्") || nxt_bare_tc.ends_with("त्") {
                            nxt_bare_tc.chars().take(nxt_bare_tc.chars().count().saturating_sub(2)).collect()
                        } else if nxt_bare_tc.ends_with('ः') || nxt_bare_tc.ends_with('ं') {
                            nxt_bare_tc.chars().take(nxt_bare_tc.chars().count().saturating_sub(1)).collect()
                        } else {
                            nxt_bare_tc.clone()
                        };
                        let joined_probe = format!("{}{}", old_bare, nxt_probe);
                        let joined_norm = joined_probe.replace("त्त्व", "त्व");
                        let mula_norm = mula_compact.replace("त्त्व", "त्व");
                        if !nxt_probe.is_empty() && (mula_compact.contains(&joined_probe) || mula_norm.contains(&joined_norm)) {
                            findings.push(AuditFinding {
                                category: "split_tatpurusha_compound".into(),
                                path: path.to_string(),
                                line: ln.clone(),
                                detail: format!("bare-stem arrow '{} → {}' before accented '{}' likely splits a single compound ('{}-{}', पा॰ ६.१.२२३ / ६.२.१३९)", old_tok, new_tok, nxt_tok_tc, old_bare, nxt_tok_tc),
                            });
                        }
                    }
                }
            }

            // 10b3. Possible vocative देवीः mis-accented as nominative देवीः᳓
            if new_tok == "देवीः᳓"
                && !prov.contains("आमन्त्रित")
                && !prov.contains("८.१.१९")
                && !prov.contains("६.१.१९८")
            {
                let voc_2pl_verbs = ["धत्त","वहत","हित","यच्छत","इत","एत","पश्यत","पिबत","कृणुत","कुरुत","दत्त","जिन्वत","स्पृशत","उक्षत","ऊढ्वम्","प्रतिगृह्णीत","गृह्णीत","स्थ","स्त"];
                let voc_2pl_prons = ["वः","यूयम्","युष्मान्"];
                let vp_bang = blk.vp.contains("देवीर्!") || blk.vp.contains("देवीः!");
                let has_2pl_cue = block_bares.iter().any(|w| voc_2pl_verbs.contains(&w.as_str()) || voc_2pl_prons.contains(&w.as_str()));
                let not_acc_or_rel = !["याः","अपः","चतस्रः"].contains(&prev_bare.as_str());
                if vp_bang || (has_2pl_cue && not_acc_or_rel) {
                    let hint = if idx_it == 0 { "दे᳓वीः (पा॰ ६.१.१९८)" } else { "देवीः (पा॰ ८.१.१९)" };
                    findings.push(AuditFinding {
                        category: "possible_vocative_devih".into(),
                        path: path.to_string(),
                        line: ln.clone(),
                        detail: format!("'देवीः᳓' in 2pl/vocative context may be vocative {}", hint),
                    });
                }
            }

            // 10c. Devanagari ङ्/ड् OCR confusion
            let ok_ng_stems = ["प्राङ्","प्रत्यङ्","उदङ्","तिर्यङ्","अर्वाङ्","सम्यङ्","न्यङ्","अपाङ्","पराङ्","अधराङ्","सध्र्यङ्","सदृङ्","दध्र्यङ्","अन्वाङ्","अभ्याङ्","अध्याङ्","सध्रीङ्","प्रतीङ्","समीङ्","अवाङ्","विश्वङ्","विष्ङ्","वृङ्धि","अङ्धि","युङ्धि","भङ्धि","वृङ्ध्व","अङ्ध्व","युङ्ध्व"];
            if bare_ref.contains('ङ') && (re_bad_ng_for_d().is_match(&bare_ref) || (re_ng_bad_ctx().is_match(&bare_ref) && !ok_ng_stems.iter().any(|ok| bare_ref.contains(ok)))) {
                findings.push(AuditFinding { category: "suspicious_ng_for_d_ocr".into(), path: path.to_string(), line: ln.clone(), detail: format!("suspicious 'ङ्' in '{}' (likely Devanagari ड्/ङ् OCR confusion)", new_tok) });
            }

            // 10c-bis. Halanta-trailing US accent mark in padapāṭha (e.g. अन्᳓धा, अर्वन्᳓)
            if re_halanta_accent().is_match(&new_tok) {
                findings.push(AuditFinding {
                    category: "halanta_accent_mark".into(),
                    path: path.to_string(),
                    line: ln.clone(),
                    detail: format!("accent mark placed after halanta (्[᳓᳙]) in '{}'; move accent to the vowel", new_tok),
                });
            }

            // 10c-ter. गति + क्त forced to antodātta instead of पा॰ ६.२.४९ गतिरनन्तरः
            if (is_arrow || !mula_has_accents) && re_gati_kta_antodatta().is_match(&new_tok) {
                const KTA_ANTODATTA_EXCEPTIONS: &[&str] = &[
                    "निष्कृत", "निस्कृत", "निःकृत",
                    "परिसूत",
                    "संहित", "सम्हित",
                    "संमित", "सम्मित",
                    "उन्नत", "उत्नत",
                    "अवसृष्ट",
                    "परिश्रुत",
                    "त्रेधाविहित",
                ];
                let is_exc = KTA_ANTODATTA_EXCEPTIONS.iter().any(|ex| bare_ref.starts_with(ex));
                let cites_wrong_rule = prov.contains("६.२.१३९") || prov.contains("६.२.१४४") || prov.contains("३.१.३");
                let has_corpus_attestation = re_corpus_count_tag().is_match(&prov) && !prov.contains("-0/");
                if !is_exc && (cites_wrong_rule || (!mula_has_accents && !has_corpus_attestation)) {
                    findings.push(AuditFinding {
                        category: "gati_kta_antodatta_6249".into(),
                        path: path.to_string(),
                        line: ln.clone(),
                        detail: format!("'{}' accents क्त suffix instead of immediately preceding gati (पा॰ ६.२.४९ गतिरनन्तरः overrides ६.२.१३९/६.२.१४४)", new_tok),
                    });
                }
            }

            // 10c-quater. Hyphenated upasarga-tiṅanta in padapāṭha (e.g. आ-अ᳓ङ्क्ते, उप-दृ᳓श्यते)
            if re_hyph_gati_prefix().is_match(&new_tok) {
                const TIN_CUES: &[&str] = &["तिङन्त", "८.१.२८", "८.१.७१", "८.१.५९", "८.१.६६", "८.१.३०", "८.१.३४"];
                const NON_TIN: &[&str] = &["क्त", "कृत्", "शतृ", "शानच्", "ल्यप्", "णमुल्", "ल्युट्", "घञ्", "तुमुन्"];
                if TIN_CUES.iter().any(|c| prov.contains(c)) && !NON_TIN.iter().any(|k| prov.contains(k)) {
                    findings.push(AuditFinding {
                        category: "unsplit_upasarga_tinanta_accented".into(),
                        path: path.to_string(),
                        line: ln.clone(),
                        detail: format!("hyphenated upasarga-tiṅanta '{}' must be split into separate upasarga and finite-verb bullets in padapāṭha", new_tok),
                    });
                }
            }

            // 10c-quinquies. Faux / self-contradictory grammatical provenances (unnumbered उणादि, फि॰ १.१ on non-antodātta, unhyphenated catch-all 6.2.1-2)
            if !new_tok.contains('-') && prov.contains("बहुव्रीहौ/तत्पुरुषे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.१–२") {
                findings.push(AuditFinding {
                    category: "faux_svara_provenance".into(),
                    path: path.to_string(),
                    line: ln.clone(),
                    detail: format!("unhyphenated '{}' carries catch-all 'बहुव्रीहौ/तत्पुरुषे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.१–२' fallback (split fused padas or fix compound derivation)", new_tok),
                });
            } else if prov.contains("उणादि") && !re_unadi_numbered().is_match(&prov) {
                findings.push(AuditFinding {
                    category: "faux_svara_provenance".into(),
                    path: path.to_string(),
                    line: ln.clone(),
                    detail: format!("unnumbered 'उणादि' provenance on '{}' — cite exact उणा॰ X.Y sūtra or remove faux derivation", new_tok),
                });
            } else if (prov.contains("फि॰ १.१") || prov.contains("फिषोऽन्त"))
                && !prov.contains("समास")
                && !prov.contains("बहुव्रीहौ")
            {
                let (syls, mks) = syllables_with_marks(&new_tok.replace('-', ""));
                let n_s = syls.len();
                let last_acc = mks.iter().rposition(|m| !m.is_empty());
                if let Some(la) = last_acc {
                    const CASE_1SYL: &[&str] = &[
                        "स्य","ाय","ेन","ेण","ेषु","ासु","िषु","ुषु","भ्यः","भिः","भ्याम्",
                        "णाम्","नाम्","ानि","िनि","ुनि","योः","ये","वे","ते","से","ने","मे",
                    ];
                    let is_end = la + 1 == n_s || (n_s >= 2 && la + 2 == n_s && CASE_1SYL.iter().any(|e| bare_ref.ends_with(e)));
                    if !is_end {
                        findings.push(AuditFinding {
                            category: "faux_svara_provenance".into(),
                            path: path.to_string(),
                            line: ln.clone(),
                            detail: format!("'फि॰ १.१' (फिषोऽन्त उदात्तः) contradicts non-antodātta accent on '{}'", new_tok),
                        });
                    }
                }
            }

            // 10c-sexies. Pūrvapada-prakṛti-svara (पा॰ ६.२.१ / ६.२.२) guards:
            // (a) Accent on uttarapada while citing 6.2.1/6.2.2 (`accent_on_uttarapada_621`)
            // (b) Provenance cites uttarapada `(*MW*)` without pūrvapada (`uttarapada_only_prov_621`)
            // (c) Self-contradictory pūrvapada accent in provenance vs bullet (`purvapada_svara_mismatch_621`)
            if new_tok.contains('-') {
                let prim = prov.split(';').next().unwrap_or("");
                let exact_6212 = prim.contains("पूर्वपदप्रकृतिस्वर")
                    || prim.contains("बहुव्रीहौ प्रकृत्या पूर्वपदम्")
                    || Regex::new(r"पा[॰०]\s*६\.२\.[१२](?:[^०-९]|$)").unwrap().is_match(prim);
                let has_override_6212 = [
                    "६.२.१७२", "६.२.१७७", "६.२.१९९", "६.२.१०६", "६.२.११६", "६.२.११७",
                    "६.२.११९", "६.२.१३९", "६.१.२२३", "६.२.४९", "६.२.१८", "६.२.१४०",
                    "६.२.१४१", "६.२.१४४", "६.२.१४५", "६.२.१९१", "द्वन्द्व", "६.१.१७६",
                ]
                .iter()
                .any(|ex| prim.contains(ex));
                if exact_6212 && !has_override_6212 {
                    let parts: Vec<&str> = new_tok.split('-').collect();
                    if parts.len() >= 2 {
                        let earlier = parts[..parts.len() - 1].join("-");
                        let p_last = parts[parts.len() - 1];
                        if !has_svara_mark(&earlier) && has_svara_mark(p_last) {
                            findings.push(AuditFinding {
                                category: "accent_on_uttarapada_621".into(),
                                path: path.to_string(),
                                line: ln.clone(),
                                detail: format!("'{}' accents uttarapada '{}' while citing pūrvapada rule पा॰ ६.२.१/६.२.२ (use पा॰ ६.२.१७२/६.२.११९/६.२.१३९ or fix accent)", new_tok, p_last),
                            });
                        }
                        let p0_bare = strip_marks_for_probe(&earlier).replace('-', "");
                        let pl_bare = strip_marks_for_probe(p_last);
                        let p0_stem: String = p0_bare.chars().take(p0_bare.chars().count().saturating_sub(1).max(2)).collect();
                        let pl_stem: String = pl_bare.chars().take(pl_bare.chars().count().saturating_sub(1).max(2)).collect();
                        let prim_bare = strip_marks_for_probe(prim);
                        if prim.contains("(*MW*)")
                            && pl_stem.chars().count() >= 3
                            && prim_bare.contains(&pl_stem)
                            && !prim_bare.contains(&p0_stem)
                        {
                            findings.push(AuditFinding {
                                category: "uttarapada_only_prov_621".into(),
                                path: path.to_string(),
                                line: ln.clone(),
                                detail: format!("'{}' under पा॰ ६.२.१/६.२.२ cites uttarapada '{}' (*MW*) without checking pūrvapada '{}' attested prakṛti-svara", new_tok, p_last, parts[0]),
                            });
                        }
                        if parts.len() == 2 && has_svara_mark(parts[0]) {
                            let p0_marks = syllables_with_marks(parts[0]).1;
                            let mut self_contradicted_621 = false;
                            let mut p0_cited_matching_corpus = false;
                            let prim_has_corpus = re_corpus_count_tag().is_match(prim);
                            for wtok in prim.split(|c: char| c.is_whitespace() || matches!(c, '(' | ')' | ',' | '+' | ';')) {
                                if !has_svara_mark(wtok) { continue; }
                                let wb = strip_marks_for_probe(wtok).replace('-', "");
                                let wb_stem = wb.trim_end_matches(&['ः', 'ं'][..]);
                                if wb == p0_bare || wb_stem == p0_bare {
                                    let wm = syllables_with_marks(wtok).1;
                                    if wm == p0_marks {
                                        if prim_has_corpus {
                                            p0_cited_matching_corpus = true;
                                        }
                                        break;
                                    }
                                    if wb == p0_bare && wm.len() == p0_marks.len() {
                                        self_contradicted_621 = true;
                                        findings.push(AuditFinding {
                                            category: "purvapada_svara_mismatch_621".into(),
                                            path: path.to_string(),
                                            line: ln.clone(),
                                            detail: format!("'{}' has pūrvapada '{}' contradicting cited prakṛti-svara '{}' under पा॰ ६.२.१/६.२.२", new_tok, parts[0], wtok),
                                        });
                                        break;
                                    }
                                }
                            }
                            if !self_contradicted_621
                                && !p0_cited_matching_corpus
                                && !prim.contains("नञ्")
                                && p0_marks.len() >= 2
                                && p0_marks.iter().filter(|m| !m.is_empty()).count() == 1
                                && !matches!(
                                    p0_bare.as_str(),
                                    "अ" | "अन्" | "स" | "सु" | "दुः" | "दुर्" | "निः" | "निर्" | "कु"
                                        | "चतुर्" | "चतुः" | "चतुष्" | "चतुस्" | "पञ्च"
                                )
                            {
                                if let Some(ctr) = counter {
                                    let self_corpus = infer_self_corpus_from_path(path);
                                    let profs = ctr.prakrti_svara_profiles(&p0_bare, self_corpus);
                                    if let Some(best) = profs.first() {
                                        let tot_all: i64 = profs.iter().map(|p| p.total_count).sum();
                                        let cur_cnt: i64 = profs
                                            .iter()
                                            .filter(|p| p.marks == p0_marks)
                                            .map(|p| p.total_count)
                                            .sum();
                                        if best.marks != p0_marks
                                            && best.marks.len() == p0_marks.len()
                                            && cur_cnt == 0
                                            && best.total_count >= 2
                                            && best.total_count * 10 >= tot_all * 9
                                            && ctr.independent_pada_or_stem_count(&new_tok, self_corpus) == 0
                                        {
                                            findings.push(AuditFinding {
                                                category: "purvapada_corpus_svara_mismatch_621".into(),
                                                path: path.to_string(),
                                                line: ln.clone(),
                                                detail: format!(
                                                    "'{}' under पा॰ ६.२.१/६.२.२ has unattested pūrvapada '{}' (0 hits) vs unanimous prakṛti-svara '{}' ({} hits: {})",
                                                    new_tok, parts[0], best.sample_form, best.total_count, best.citation
                                                ),
                                            });
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // dual-accent strip / false compound-two-padas
            if is_arrow {
                let n_old_acc = old_tok.chars().filter(|c| *c==US_UDATTA || *c==US_SVARITA).count();
                let n_new_acc = new_tok.chars().filter(|c| *c==US_UDATTA || *c==US_SVARITA).count();
                let is_true_dual_accent_stem = {
                    const DUAL_STEMS: &[&str] = &[
                        "बृहस्पति","बृहस्पत","ब्रह्मणस्पति","ब्रह्मणस्पत","वाचस्पति","वाचस्पत",
                        "शचीपति","शचीपत","वनस्पति","वनस्पत","सदसस्पति","जगतस्पति","रायस्पोष",
                        "नराशंस","तनूनपात्","द्यावा","मित्रावरुण","इन्द्रावरुण","इन्द्राग्नी",
                        "इन्द्राविष्णू","इन्द्राबृहस्पती","इन्द्रासोमा","अग्नीषोम","अग्निषोम","सोमारुद्र",
                        "अहोरात्र","परिधातवै","उषासानक्ता","नक्तोषासा","नाभानेदिष्ठ","शुनश्शेप","शुनासीर",
                        "यातवै","वोढवे","हन्तवै","अनुएतवै","अन्वेतवै","अभिचरितवै",
                        "अग्नाविष्णू","अग्नीवरुण","शण्डामर्क","शुक्रामन्थिन","बम्बाविश्ववयस",
                        "अङ्गापरूंषि","इध्माबर्हि","सत्यराजान्","विश्वेदेवा","मातरापितरा",
                        "सूर्याचन्द्रमस","इन्द्रापूष","इन्द्रावायू",
                    ];
                    DUAL_STEMS.iter().any(|st| bare_ref.contains(st))
                };
                if n_old_acc == 2 && n_new_acc < 2 && is_true_dual_accent_stem && {
                    let parts: Vec<&str> = old_tok.split('-').collect();
                    parts.len() == 2
                        && !strip_marks_for_probe(parts[0]).is_empty()
                        && !strip_marks_for_probe(parts[1]).is_empty()
                        && parts[0].chars().filter(|c| *c==US_UDATTA || *c==US_SVARITA).count() == 1
                        && parts[1].chars().filter(|c| *c==US_UDATTA || *c==US_SVARITA).count() == 1
                }
                    && !["आमन्त्रित","६.१.१९८","८.१.१९","समाहारद्वन्द्व"].iter().any(|tag| prov.contains(tag))
                    && (prov.contains("अनेकोदात्त") || !["इन्द्राग्नी","रायस्पोष","ओषधिवनस्पत"].iter().any(|ex| bare_ref.starts_with(ex))) {
                    findings.push(AuditFinding { category: "false_dual_accent_strip".into(), path: path.to_string(), line: ln.clone(), detail: format!("'{} → {}' strips legal dual-udātta (पा॰ ६.२.१४०–१४१ देवताद्वन्द्व/वनस्पत्यादि)", old_tok, new_tok) });
                }
                if n_old_acc == 2 && n_new_acc == 1 && old_tok.contains('-') && ["आउत","आयन्","सुवर्गताः","इडस्पदे","इळस्पदे"].contains(&bare_ref.as_str()) {
                    findings.push(AuditFinding { category: "false_compound_two_padas".into(), path: path.to_string(), line: ln.clone(), detail: format!("'{} → {}' falsely clubs two separate accented padas into a compound", old_tok, new_tok) });
                }
            }

            // 10c2. non-initial accented vocative (general)
            if idx_it > 0 && pure_voc_sg_set().contains(bare_ref.as_str()) && has_svara_mark(&new_tok) && !prov.contains("६.१.१९८") && !prov.contains("८.१.७२") && !prov.contains("८.१.१९") && !prov.contains("पादादि") && !prov.contains("वाक्यादि") && !["आह","उवाच","आहुः","इति"].contains(&prev_bare.as_str()) {
                let src_v = sanscript::accent::strip_accents(if blk.mula.is_empty() { blk.vp.trim() } else { blk.mula.trim() });
                let v_probe_full = if bare_ref.chars().count() >= 4 { let mut c:Vec<char>=bare_ref.chars().collect(); c.pop(); c.into_iter().collect::<String>() } else { bare_ref.clone() };
                let v_probe: String = v_probe_full.chars().take(4.min(v_probe_full.chars().count())).collect();
                let init_pat = format!(r"(?:^|[।॥\n]\s*[-+]?(?:\+\+\+\([^)]*\)\+\+\+\s*)?){}", regex::escape(&v_probe));
                let n_init = if !src_v.is_empty() && !v_probe.is_empty() { Regex::new(&init_pat).unwrap().find_iter(&src_v).count() } else { 0 };
                let mut at_line_start = false;
                if n_init > 0 {
                    let n_all = Regex::new(&regex::escape(&v_probe)).unwrap().find_iter(&src_v).count();
                    if n_init >= n_all { at_line_start = true; }
                    else {
                        let prev_core = Regex::new(r"[ःम्न्]$").unwrap().replace(&prev_bare, "").to_string();
                        let prev_tail: String = if prev_core.chars().count()>=2 { prev_core.chars().rev().take(2).collect::<Vec<_>>().into_iter().rev().collect() } else { prev_core.clone() };
                        if !prev_tail.is_empty() && Regex::new(&format!(r"{}[^\n।॥]{{0,5}}[।॥\n]\s*[-+]?(?:\+\+\+\([^)]*\)\+\+\+\s*)?{}", regex::escape(&prev_tail), regex::escape(&v_probe))).unwrap().is_match(&src_v) { at_line_start = true; }
                    }
                }
                if !at_line_start {
                    findings.push(AuditFinding { category: "non_initial_accented_vocative".into(), path: path.to_string(), line: ln.clone(), detail: format!("non-pāda-initial accented vocative '{}' (expected anudātta by पा॰ ८.१.१९)", new_tok) });
                }
            }

            // 10d. main-clause accented finite verb
            if idx_it > 0 && !new_tok.contains('-') && unambiguous_main_clause_verbs().contains(bare_ref.as_str()) && has_svara_mark(&new_tok)
                && !["शतृ","शानच्","क्त","कृत्","प्रातिपदिक","समास","ल्युट्","आमन्त्रित","८.१.६६","८.१.३०","८.१.३१","८.१.३२","८.१.३३","८.१.३४","८.१.३५","८.१.३६","८.१.३८","८.१.४७","८.१.५१","८.१.५६","८.१.५७","८.१.५८","८.१.५९","८.१.६३","८.१.६४","८.१.६५","८.१.७२","८.१.२९","वाक्याद","पादाद","तिङः","अप्रवृत्त","चवायोग","प्रश्ने","नञ्"].iter().any(|k| prov.contains(k))
                && !upasarga_bare_set().contains(prev_bare.as_str()) && prev_bare != "निः" && prev_bare != "दुः"
                && !pure_voc_sg_set().contains(prev_bare.as_str())
                && !unambiguous_main_clause_verbs().contains(prev_bare.as_str())
                && !prev_prov_gati.contains("आमन्त्रित") && !prev_prov_gati.contains("तिङन्त")
                && !["इव","चन","चित्","यत्","यद्","हि","तु"].contains(&next_bare.as_str())
                && !clause_words.iter().any(|w| main_verb_subord_triggers().contains(w.as_str())) {
                let src_mv = sanscript::accent::strip_accents(if blk.mula.is_empty() { blk.vp.trim() } else { blk.mula.trim() });
                let mv_probe: String = bare_ref.chars().take(4.min(bare_ref.chars().count())).collect();
                let mv_init_pat = format!(r"(?:^|[।॥\n]\s*[-+]?(?:\+\+\+\([^)]*\)\+\+\+\s*)?){}", regex::escape(&mv_probe));
                let n_mv_init = if !src_mv.is_empty() && !mv_probe.is_empty() { Regex::new(&mv_init_pat).unwrap().find_iter(&src_mv).count() } else { 0 };
                let mut mv_at_start = false;
                if n_mv_init > 0 {
                    let n_mv_all = Regex::new(&regex::escape(&mv_probe)).unwrap().find_iter(&src_mv).count();
                    if n_mv_init >= n_mv_all { mv_at_start = true; }
                    else {
                        let prev_core_mv = Regex::new(r"[ःम्न्]$").unwrap().replace(&prev_bare, "").to_string();
                        let prev_tail_mv: String = if prev_core_mv.chars().count()>=2 { prev_core_mv.chars().rev().take(2).collect::<Vec<_>>().into_iter().rev().collect() } else { prev_core_mv.clone() };
                        if !prev_tail_mv.is_empty() && Regex::new(&format!(r"{}[^\n।॥]{{0,5}}[।॥\n]\s*[-+]?(?:\+\+\+\([^)]*\)\+\+\+\s*)?{}", regex::escape(&prev_tail_mv), regex::escape(&mv_probe))).unwrap().is_match(&src_mv) { mv_at_start = true; }
                    }
                }
                if !mv_at_start {
                    findings.push(AuditFinding { category: "main_clause_accented_verb".into(), path: path.to_string(), line: ln.clone(), detail: format!("non-pāda-initial main-clause accented finite verb '{}' (expected anudātta by पा॰ ८.१.२८)", new_tok) });
                }
            }

            // counter-based false_corpus_citation / missing_yv_corpus_counts
            if let Some(counter) = counter {
                let mentions: Vec<(String, Option<String>)> = re_tag_token().captures_iter(&prov).map(|c| (c.get(1).unwrap().as_str().to_string(), c.get(2).map(|m| m.as_str().to_string()))).collect();
                if !mentions.is_empty() {
                    let mentioned_corpora: HashSet<String> = mentions.iter().map(|(c,_)| c.clone()).collect();
                    if is_arrow {
                        let mut seen_bare: HashSet<String> = HashSet::new();
                        for (corp, cnt) in &mentions {
                            if cnt.is_some() || seen_bare.contains(corp) { continue; }
                            seen_bare.insert(corp.clone());
                            let (_ne, new_stem) = counter_count_with_stem(Some(counter), &new_tok, corp);
                            let (old_exact, old_stem) = counter_count_with_stem(Some(counter), &old_tok, corp);
                            if new_stem == 0 && old_stem > 0 {
                                findings.push(AuditFinding { category: "false_corpus_citation".into(), path: path.to_string(), line: ln.clone(), detail: format!("*{}*: NEW={} unattested (0) while OLD={} attested ({}/{})", corp, new_tok, old_tok, old_exact, old_stem) });
                            }
                        }
                    } else if !re_sutra_ref().is_match(&prov) && !prov.contains("अनाम्नातम्") && !prov.contains("Weber") && !prov.contains("श्रीधरादि") && !Regex::new(r"-[1-9]|/[1-9]").unwrap().is_match(&prov) {
                        let all_zero = mentioned_corpora.iter().all(|corp| {
                            let c = counter_count(Some(counter), &new_tok, corp);
                            let (_e,s) = counter_count_with_stem(Some(counter), &new_tok, corp);
                            c == 0 && s == 0
                        });
                        if all_zero {
                            let mut yv_pos: BTreeMap<String,i64> = BTreeMap::new();
                            for c in yv_corpora() { let v = counter_count(Some(counter), &new_tok, c); if v>0 { yv_pos.insert(c.to_string(), v); } }
                            if !yv_pos.is_empty() {
                                findings.push(AuditFinding { category: "missing_yv_corpus_counts".into(), path: path.to_string(), line: ln.clone(), detail: format!("cited={:?} all 0 for {}, attested in YV={:?}", {let mut v:Vec<_>=mentioned_corpora.iter().cloned().collect(); v.sort(); v}, new_tok, yv_pos) });
                            }
                        }
                    }
                }
            }
        }

        // uncompacted_variant_padapatha / split mismatch checks are in python project dedup - seam
        // (kept as python-seam in shell to avoid pulling veda.dedup into Rust)
    }

    (findings, blocks.len())
}

pub fn audit_directory_trees(
    roots: Vec<String>,
    check_vp_tiikaa_includes: bool,
    base_dir: Option<String>,
    counter: Option<&dyn CounterLike>,
    summary_include_substring: Option<String>,
) -> CorpusAuditReport {
    audit_directory_trees_with_options(
        roots,
        true,
        false,
        check_vp_tiikaa_includes,
        base_dir,
        counter,
        summary_include_substring,
    )
}

pub fn audit_directory_trees_with_options(
    roots: Vec<String>,
    include_validator_issues: bool,
    include_reconciler_diffs: bool,
    check_vp_tiikaa_includes: bool,
    base_dir: Option<String>,
    counter: Option<&dyn CounterLike>,
    summary_include_substring: Option<String>,
) -> CorpusAuditReport {
    let mut report = CorpusAuditReport::default();
    let mut seen: HashSet<String> = HashSet::new();
    let mut candidates: Vec<String> = Vec::new();
    for root in &roots {
        let p = Path::new(root);
        if !p.exists() { continue; }
        if p.is_file() {
            candidates.push(root.clone());
        } else {
            // walk
            let mut stack = vec![p.to_path_buf()];
            let mut files: Vec<String> = Vec::new();
            while let Some(dir) = stack.pop() {
                if let Ok(entries) = fs::read_dir(&dir) {
                    let mut ents: Vec<_> = entries.filter_map(|e| e.ok()).collect();
                    ents.sort_by_key(|e| e.path());
                    for e in ents {
                        let ep = e.path();
                        if ep.is_dir() { stack.push(ep); }
                        else if ep.extension().and_then(|x| x.to_str()) == Some("md") { files.push(ep.to_string_lossy().to_string()); }
                    }
                }
            }
            files.sort();
            candidates.extend(files);
        }
    }

    for path in candidates {
        let ap = match fs::canonicalize(&path) { Ok(p) => p.to_string_lossy().to_string(), Err(_) => path.clone() };
        if !seen.insert(ap.clone()) { continue; }
        let rel = if let Some(base) = &base_dir {
            let basep = std::fs::canonicalize(base).unwrap_or_else(|_| std::path::PathBuf::from(base));
            ap.strip_prefix(basep.to_string_lossy().as_ref()).unwrap_or(&ap).trim_start_matches('/').to_string()
        } else { ap.clone() };
        let txt = match fs::read_to_string(&ap) { Ok(t) => t, Err(_) => continue };

        if ap.replace('\\', "/").contains("/vishvAsa-prastutiH/") {
            if check_vp_tiikaa_includes {
                report.findings.extend(audit_vp_file_for_tiikaa_includes(&txt, &rel));
            }
            let norm_ap = ap.replace('\\', "/");
            if norm_ap.contains("/ekAgnikANDam/vishvAsa-prastutiH/") && has_external_ek_vp_include(&txt) {
                report.findings.push(AuditFinding { category: "redundant_ek_external_wrapper".into(), path: rel.clone(), line: "js_include".into(), detail: "ekAgnikANDam VP js_includes external mantra; delete wrapper pair and replace host refs".into() });
            }
            continue;
        }

        if !txt.contains("पद-पाठः (यान्त्रिकः") { continue; }

        let vp_path = paired_vp_path(&ap);
        let vp_txt = vp_path.as_ref().and_then(|p| fs::read_to_string(p).ok());
        report.files_scanned += 1;
        let (mut file_findings, n_blocks) = audit_padapatha_markdown_with_options(
            &txt,
            &rel,
            vp_txt.as_deref(),
            include_validator_issues,
            include_reconciler_diffs,
            Some(ap.replace('\\', "/").contains("/ekAgnikANDam/")),
            counter,
            summary_include_substring.as_deref(),
        );
        // ensure path set
        for f in file_findings.iter_mut() { if f.path.is_empty() { f.path = rel.clone(); } }
        report.blocks_scanned += n_blocks;
        report.findings.extend(file_findings);
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_strip_marks_for_probe() {
        assert_eq!(strip_marks_for_probe("अग्नि᳓म्"), "अग्निम्");
        assert_eq!(strip_marks_for_probe("दीप्य᳓मान"), "दीप्यमान");
    }

    #[test]
    fn test_extract_canonical_blocks_skips_js_include() {
        let md = r#"
<div class="js_include" url="/foo/bar.md">
<details><summary>मूलम्</summary>

अ॒ग्निम् ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः)</summary>

- अग्नि᳓म् (*TS*-293)
</details>
</div>

<details><summary>मूलम्</summary>

इ॒मम् ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः)</summary>

- इम᳓म् (*TS*-107)
</details>
<details><summary>हरदत्तः</summary>

इमम् इति ।
</details>
"#;
        let blocks = extract_canonical_padapatha_blocks(md, None, None);
        assert_eq!(blocks.len(), 1);
        assert!(blocks[0].pp_body.contains("इम᳓म्"));
        assert!(blocks[0].commentaries.contains_key("हरदत्तः"));
    }

    #[test]
    fn test_audit_vp_file_for_tiikaa_includes() {
        let vp = "+++\ntitle=\"01\"\n+++\n<div class=\"js_include\" url=\"/vedAH_yajuH/taittirIyam/foo/sarvASh_TIkAH/01_other.md\"></div>\n";
        let findings = audit_vp_file_for_tiikaa_includes(vp, "01_test.md");
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].category, "vp_includes_tiikaa");
    }

    #[test]
    fn test_audit_padapatha_markdown_flags_commentator_and_svarita() {
        let md = r#"
<details><summary>मूलम्</summary>

अ॒ग्निम् आ॒र्द्रया॑ ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः)</summary>

- अग्नि᳓म् (*TS*-293 — भास्करः)
- आर्द्र᳓या (*TB*-1, पा॰ ३.१.३ — हरदत्तः)
- एजा᳓य (छान्दसो जकारः — हरदत्तः)
</details>
<details><summary>हरदत्तः</summary>

आर्द्रया आज्याक्तया । एजाय एतेर्लिटि छान्दसो जकारः ।
</details>
"#;
        let (findings, n) = audit_padapatha_markdown(md, "test.md", None, None, None, None);
        eprintln!("FINDINGS={:?}", findings);
        assert_eq!(n, 1);
        assert!(findings.iter().any(|f| f.category=="commentator_missing_block" && f.line.contains("अग्नि᳓म्")));
        assert!(findings.iter().any(|f| f.category=="commentator_unstated_svara" && f.line.contains("आर्द्र᳓या")));
        assert!(!findings.iter().any(|f| f.line.contains("एजा᳓य")));
    }

    #[test]
    fn test_audit_svarita_824_placement() {
        let md = r#"
<details><summary>मूलम्</summary>

श्व॑श्र्वः ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः)</summary>

- श्व᳙श्र्वः (उदात्तस्वरितयोर्यणः स्वरितोऽनुदात्तस्य पा॰ ८.२.४)
- त᳙त्र (उदात्तस्वरितयोर्यणः स्वरितोऽनुदात्तस्य पा॰ ८.२.४)
</details>
"#;
        let (findings, _) = audit_padapatha_markdown(md, "yan.md", None, None, None, None);
        let hits: Vec<_> = findings.iter().filter(|f| f.category=="svarita_824_placement").collect();
        assert_eq!(hits.len(), 1);
        assert!(hits[0].line.contains("त᳙त्र"));
    }

    #[test]
    fn test_audit_possible_vocative_devih() {
        let md = r#"
<details open><summary>विश्वास-प्रस्तुतिः</summary>

म᳓यि क्षत्रं᳓ व᳓र्च आ᳓ धत्त देवीः᳓ ॥
</details>
<details><summary>मूलम्</summary>

मयि क्षत्रं वर्च आ धत्त देवीः ॥
</details>
<details><summary>पद-पाठः (यान्त्रिकः)</summary>

- म᳓यि (*TS*-57)
- क्षत्र᳓म् (*TS*-33)
- व᳓र्चः (*TS*-31)
- आ᳓ (*TS*-1105)
- धत्त (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, *TS*-16)
- देवीः᳓ (*TS*-16/38)
</details>
"#;
        let (findings, _) = audit_padapatha_markdown(md, "voc_devih.md", None, None, None, None);
        let hits: Vec<_> = findings.iter().filter(|f| f.category == "possible_vocative_devih").collect();
        assert_eq!(hits.len(), 1);
        assert!(hits[0].detail.contains("पा॰ ८.१.१९"));

        // Nominative / accusative 3pl context must NOT fire:
        let md_nom = r#"
<details><summary>मूलम्</summary>

अपो देवीर् उप ब्रुवे ॥
</details>
<details><summary>पद-पाठः (यान्त्रिकः)</summary>

- अपः᳓ (*TS*-54)
- देवीः᳓ (*TS*-16/38)
- उ᳓प (*TS*-723)
- ब्रुवे (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)
</details>
"#;
        let (f_nom, _) = audit_padapatha_markdown(md_nom, "nom_devih.md", None, None, None, None);
        assert!(!f_nom.iter().any(|f| f.category == "possible_vocative_devih"));
    }

    #[test]
    fn test_audit_split_tatpurusha_compound() {
        let md = r#"
<details><summary>मूलम्</summary>

ना॒राय॒णप॑रं ब्र॒ह्म॒ त॒त्वन्ना॑राय॒णः प॑रः ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः - 1/4 व्यत्यस्त-स्वराः)</summary>

- नारायण᳓-परम् (बहुव्रीहौ पा॰ ६.२.१)
- ब्रह्म → **ब्र᳓ह्म** (*TS*-70/157)
- तत्त्व᳓म् (प्रत्ययस्वरः पा॰ ३.१.३)
- नारायणः᳓ (*MW*)
</details>
"#;
        let (findings, _) = audit_padapatha_markdown(md, "brahma_tattva.md", None, None, None, None);
        let hits: Vec<_> = findings.iter().filter(|f| f.category == "split_tatpurusha_compound").collect();
        assert_eq!(hits.len(), 1);
        assert!(hits[0].detail.contains("ब्रह्म-तत्त्व᳓म्"));
    }

    #[test]
    fn test_audit_false_dual_accent_strip_precision() {
        let md = r#"
<details><summary>मूलम्</summary>

इ᳓न्द्राव᳓रुणयोः वि᳓श्वेदेवाः᳓ स्व᳓धा᳓ अज᳓र᳓म् ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः - 4/4 व्यत्यस्त-स्वराः)</summary>

- इ᳓न्द्रा-व᳓रुणयोः → **इ᳓न्द्रावरुणयोः** (अनेकोदात्त-दोषः पा॰ ६.१.१५८)
- वि᳓श्वे-देवाः᳓ → **वि᳓श्वे-देवाः** (अनेकोदात्त-दोषः पा॰ ६.१.१५८)
- स्व᳓-धा᳓ → **स्व-धा᳓** (अनेकोदात्त-दोषः पा॰ ६.१.१५८)
- अ-ज᳓र᳓म् → **अ-ज᳓रम्** (अनेकोदात्त-दोषः पा॰ ६.१.१५८)
</details>
"#;
        let (findings, _) = audit_padapatha_markdown(md, "dual_prec.md", None, None, None, None);
        let hits: Vec<_> = findings.iter().filter(|f| f.category == "false_dual_accent_strip").collect();
        assert_eq!(hits.len(), 2);
        assert!(hits.iter().any(|h| h.line.contains("इ᳓न्द्रा-व᳓रुणयोः")));
        assert!(hits.iter().any(|h| h.line.contains("वि᳓श्वे-देवाः᳓")));
    }

    #[test]
    fn test_audit_halanta_accent_and_gati_kta_6249() {
        let md = r#"
<details open><summary>विश्वास-प्रस्तुतिः (यन्त्र-स्वरः)</summary>

अन्᳓धा उपहितं᳓ निष्कृतं᳓ न॒मः । देवम्॑ ।
</details>
<details><summary>मूलम्</summary>

अन्धा उपहितं निष्कृतं नमः । देवम् ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः)</summary>

- अन्᳓धा (*RV*-2)
- उप-हित᳓म् (गतिकारकोपपदात् कृत् पा॰ ६.२.१३९)
- निस्-कृत᳓म् (*TS*-10)
- न᳓मः (*TS*-100)
- देव᳓म् (*TS*-50)
</details>
"#;
        let (findings, _) = audit_padapatha_markdown(md, "kta_hal.md", None, None, None, None);
        let hal: Vec<_> = findings.iter().filter(|f| f.category == "halanta_accent_mark").collect();
        let kta: Vec<_> = findings.iter().filter(|f| f.category == "gati_kta_antodatta_6249").collect();
        assert_eq!(hal.len(), 2, "expected 1 VP + 1 PP halanta accent finding, got {:?}", hal);
        assert_eq!(kta.len(), 1, "expected 1 gati+kta finding (skipping निस्-कृत᳓म्), got {:?}", kta);
        assert!(kta[0].line.contains("उप-हित᳓म्"));
    }

    #[test]
    fn test_audit_unsplit_upasarga_tinanta_accented() {
        let md = r#"
<details><summary>मूलम्</summary>

आङ्क्ते उपदृश्यते ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः - 1/2 व्यत्यस्त-स्वराः)</summary>

- आ-अङ्क्ते᳓ → **आ-अ᳓ङ्क्ते** (चवायोगे प्रथमा पा॰ ८.१.५९, तिङि चोदात्तवति पा॰ ८.१.७१)
- उप-दृ᳓श्यते (यद्वृत्तान्नित्यम् पा॰ ८.१.६६, तिङि चोदात्तवति पा॰ ८.१.७१)
</details>
"#;
        let (findings, _) = audit_padapatha_markdown(md, "upas_tin.md", None, None, None, None);
        let hits: Vec<_> = findings.iter().filter(|f| f.category == "unsplit_upasarga_tinanta_accented").collect();
        assert_eq!(hits.len(), 2, "expected 2 unsplit_upasarga_tinanta_accented findings, got {:?}", hits);
    }

    #[test]
    fn test_audit_faux_svara_provenance() {
        let md = r#"
<details><summary>मूलम्</summary>

अद्गणं विप्रसन्ने देवः ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः)</summary>

- अ᳓द्गणम् (ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७, उणादिप्रत्ययस्वरः)
- विप्र᳓सन्ने (प्रत्ययस्वरः पा॰ ३.१.३, फि॰ १.१)
- देवः᳓ (फिषोऽन्त उदात्तः फि॰ १.१)
</details>
"#;
        let (findings, _) = audit_padapatha_markdown(md, "faux_prov.md", None, None, None, None);
        let hits: Vec<_> = findings.iter().filter(|f| f.category == "faux_svara_provenance").collect();
        assert_eq!(hits.len(), 2, "expected 2 faux_svara_provenance findings (skipping antodatta देवः᳓), got {:?}", hits);
    }

    #[test]
    fn test_audit_flags_bare_mula_provenance() {
        let md = r#"
<details><summary>मूलम्</summary>

वि॒प्रस॑न्ने अधमः ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः)</summary>

- विप्र᳓सन्ने (मूल-पाठः)
- अध᳓मः
</details>
"#;
        let (findings, _) = audit_padapatha_markdown(md, "mula.md", None, None, None, None);
        let hits: Vec<_> = findings.iter().filter(|f| f.category == "bare_mula_provenance").collect();
        assert_eq!(hits.len(), 2, "expected both bare (मूल-पाठः) and no-parens bullets to be flagged: {findings:?}");
    }

    #[test]
    fn test_audit_flags_pronoun_sandhi_case_mismatch() {
        let md = r#"
<details><summary>मूलम्</summary>

अपै॑तं मृ॒त्युञ्ज॑यति । ज᳓यतीमाँ᳓ल्लोकाञ् ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः - 1/5 व्यत्यस्त-स्वराः)</summary>

- अ᳓प (*TS*-136)
- एतत् → **एत᳓त्** (*TS*-319/1674)
- मृत्यु᳓म् (*TS*-6/40)
- इमा᳓त् (*TS*-0/269)
- लोका᳓न् (*TS*-51/676)
</details>
"#;
        let (findings, _) = audit_padapatha_markdown(md, "pronoun.md", None, None, None, None);
        let hits: Vec<_> = findings.iter().filter(|f| f.category == "pronoun_sandhi_case_mismatch").collect();
        assert_eq!(hits.len(), 2, "expected both एतत्(for एतं मृत्युम्) and phantom इमा᳓त् to be flagged: {findings:?}");
    }

    #[test]
    fn test_audit_flags_lexicon_only_no_derivation() {
        let md = r#"
<details><summary>मूलम्</summary>

वासा॑त्यौ चित्रौ ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः)</summary>

- वा᳓सात्यौ (*MW*)
- चित्रौ᳓ (पादादावामन्त्रितम् आद्युदात्तम्, पा॰ ६.१.१९८, *MW*)
</details>
"#;
        let (findings, _) = audit_padapatha_markdown(md, "mw_only.md", None, None, None, None);
        let hits: Vec<_> = findings.iter().filter(|f| f.category == "lexicon_only_no_derivation").collect();
        assert_eq!(hits.len(), 1, "expected bare (*MW*) without derivation to be flagged: {findings:?}");
        assert!(hits[0].line.contains("वा᳓सात्यौ"));
        assert!(hits[0].detail.contains("६.१.१९८"));
    }

    #[test]
    fn test_audit_flags_621_purvapada_defects() {
        let md = r#"
<details><summary>मूलम्</summary>

विभ्राष्टिवसनः रासभाश्वा अवाक् ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः)</summary>

- विभ्रा᳓ष्टि-वसनः (व᳓सन (*MW*), बहुव्रीहौ प्रकृत्या पूर्वपदम् पा॰ ६.२.१)
- रास᳓भ-अश्वा (रा᳓सभ (*MW*), बहुव्रीहौ प्रकृत्या पूर्वपदम् पा॰ ६.२.१)
- अ-वा᳓क् (बहुव्रीहौ पा॰ ६.२.१, *AV*-1)
- वि᳓भ्राष्टि-वसनः (वि᳓भ्राष्टि (*RV*-1, *TS*-1), बहुव्रीहौ प्रकृत्या पूर्वपदम् पा॰ ६.२.१)
</details>
"#;
        let (findings, _) = audit_padapatha_markdown(md, "bv621.md", None, None, None, None);
        assert!(findings.iter().any(|f| f.category == "uttarapada_only_prov_621" && f.line.contains("विभ्रा᳓ष्टि-वसनः")));
        assert!(findings.iter().any(|f| f.category == "purvapada_svara_mismatch_621" && f.line.contains("रास᳓भ-अश्वा")));
        assert!(findings.iter().any(|f| f.category == "accent_on_uttarapada_621" && f.line.contains("अ-वा᳓क्")));
        assert!(!findings.iter().any(|f| f.line.contains("वि᳓भ्राष्टि-वसनः")));
    }

    #[test]
    fn test_audit_flags_621_corpus_purvapada_mismatch() {
        struct MockCounter;
        impl CounterLike for MockCounter {
            fn count(&self, word: &str, corpus: &str) -> i64 {
                if word == "सु᳓मित्र-धः" && corpus == "VS-M" { 2 } else { 0 }
            }
            fn count_with_stem(&self, word: &str, corpus: &str) -> (i64, i64) {
                let c = self.count(word, corpus);
                (c, c)
            }
            fn prakrti_svara_profiles(&self, bare_stem: &str, _forbid: &str) -> Vec<PrakrtiSvaraProfile> {
                match bare_stem {
                    "विभ्राष्टि" => vec![PrakrtiSvaraProfile {
                        marks: vec!["U".into(), "".into(), "".into()],
                        sample_form: "वि᳓भ्राष्टि".into(),
                        total_count: 6,
                        citation: "*AV*-1, *KS*-2, *RV*-1, *TS*-1, *VS-M*-1".into(),
                    }],
                    "सुमित्र" => vec![PrakrtiSvaraProfile {
                        marks: vec!["".into(), "".into(), "U".into()],
                        sample_form: "सु-मित्र᳓".into(),
                        total_count: 13,
                        citation: "*RV*-7, *TS*-2".into(),
                    }],
                    "चतुर्" => vec![PrakrtiSvaraProfile {
                        marks: vec!["".into(), "U".into()],
                        sample_form: "चतु᳓र्".into(),
                        total_count: 300,
                        citation: "*RV*-23, *TS*-43".into(),
                    }],
                    "आचार्य" => vec![PrakrtiSvaraProfile {
                        marks: vec!["".into(), "".into(), "S".into()],
                        sample_form: "आ-चार्य᳙".into(),
                        total_count: 7,
                        citation: "*AV*-2, *SB-M*-3".into(),
                    }],
                    _ => Vec::new(),
                }
            }
        }

        let md = r#"
<details><summary>मूलम्</summary>

विभ्राष्टिवसनः विभ्राष्टिवसनः सुमित्रधः चतुर्व्रतः आचार्यदेवः ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः)</summary>

- विभ्रा᳓ष्टि-वसनः (बहुव्रीहौ प्रकृत्या पूर्वपदम् पा॰ ६.२.१)
- विभ्रा᳓ष्टि-वसनः (वि᳓भ्राष्टि (*RV*-1), बहुव्रीहौ प्रकृत्या पूर्वपदम् पा॰ ६.२.१)
- वि᳓भ्राष्टि-वसनः (वि᳓भ्राष्टि (*RV*-1, *TS*-1), बहुव्रीहौ प्रकृत्या पूर्वपदम् पा॰ ६.२.१)
- सु᳓मित्र-धः (बहुव्रीहौ प्रकृत्या पूर्वपदम् पा॰ ६.२.१)
- च᳓तुर्-व्रतः (बहुव्रीहौ प्रकृत्या पूर्वपदम् पा॰ ६.२.१)
- आचा᳓र्य-देवः (बहुव्रीहौ प्रकृत्या पूर्वपदम् पा॰ ६.२.१, आचा᳓र्यः *TK*-1)
</details>
"#;
        let ctr = MockCounter;
        let (findings, _) = audit_padapatha_markdown(md, "ta/12.md", None, None, Some(&ctr), None);
        let corpus_hits: Vec<_> = findings
            .iter()
            .filter(|f| f.category == "purvapada_corpus_svara_mismatch_621")
            .collect();
        assert_eq!(corpus_hits.len(), 1, "expected exactly 1 corpus 6.2.1 mismatch: {findings:?}");
        assert!(corpus_hits[0].line.contains("विभ्रा᳓ष्टि-वसनः (बहुव्रीहौ"));
        assert!(corpus_hits[0].detail.contains("वि᳓भ्राष्टि"));
        // Self-contradicting line stays purvapada_svara_mismatch_621 without duplicating corpus mismatch
        assert_eq!(
            findings.iter().filter(|f| f.category == "purvapada_svara_mismatch_621").count(),
            1
        );
    }

    #[test]
    fn test_8170_allows_three_gati_chain() {
        let md = r#"
<details><summary>मूलम्</summary>

उप॑स॒माव॑र्तन्ते ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः)</summary>

- उ᳓प (*TS*-723)
- सम् (गतिर्गतौ अनुदात्तम्, पा॰ ८.१.७०, *MS*-207)
- आ᳓ (*TS*-1105)
- वर्तन्ते (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, *TS*-3)
</details>
"#;
        let (findings, _) = audit_padapatha_markdown(md, "tb.md", None, None, None, None);
        assert!(
            !findings.iter().any(|f| f.category == "known_false_svara_antipattern"),
            "3-gati chain should not trigger 8.1.70 inverted-target finding: {findings:?}"
        );
    }
}
