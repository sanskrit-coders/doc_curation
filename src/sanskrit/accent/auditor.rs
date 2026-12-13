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

pub trait CounterLike {
    fn count(&self, word: &str, corpus: &str) -> i64;
    fn count_with_stem(&self, word: &str, corpus: &str) -> (i64, i64);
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
fn pure_voc_sg_set() -> &'static HashSet<&'static str> {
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
        let comm_all_text = blk.commentaries.values().cloned().collect::<Vec<_>>().join("\n");
        let vp_plain = strip_marks_for_probe(&Regex::new(r"\+\+\+.*?\+\+\+").unwrap().replace_all(&blk.vp, " ").to_string());

        for (idx_it, (ln, it)) in flat.iter().enumerate() {
            let prov = it.prov.clone();
            if has_inherited_note && prov.is_empty() { continue; }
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
                        let re_un = FRegex::new(&format!(r"{}[^\s{}{}᳘]*(?=\s|[।॥]|$)", regex::escape(&stem), US_UDATTA, US_SVARITA)).unwrap();
                        let re_acc = Regex::new(&format!(r"{}[^\s]*[{}{}᳘]", regex::escape(&stem), US_UDATTA, US_SVARITA)).unwrap();
                        re_un.is_match(&mula_us).unwrap_or(false) && re_acc.is_match(&mula_us)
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
                        let start = pos + p0_root.len();
                        let start = if start>0 { start-1 } else { 0 };
                        let tail = tok.get(start..).unwrap_or("");
                        if tail.contains(&p1_probe4) { return true; }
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

            // 8. Provenance guards (known false svara antipatterns + weak RV/AV + counter checks)
            // Known antipatterns (subset faithful to tests)
            let new_tok = rref.trim_matches('*').trim().to_string();
            let old_tok = ar.trim_matches('*').trim().to_string();
            let new_bare = strip_marks_for_probe(&new_tok);
            let recent_bare: Vec<String> = (idx_it.saturating_sub(3)..idx_it).map(|k| strip_marks_for_probe(&flat[k].1.r#ref)).collect();

            if new_bare == "हिंसीः" && has_svara_mark(&new_tok) {
                if prov.contains("*SB-M*-15") || prov.contains("*SB-K*-32") || (recent_bare.iter().any(|x| x=="मा") && (prov.contains("८.१.६६") || !re_sutra_ref().is_match(&prov))) {
                    findings.push(AuditFinding { category: "known_false_svara_antipattern".into(), path: path.to_string(), line: ln.clone(), detail: "prohibitive मा ... हिंसीः takes पा॰ ८.१.२८ अनुदात्तम् (not *SB-M*-15/*SB-K*-32 or पा॰ ८.१.६६)".into() });
                }
            }
            if new_bare.starts_with("दीप्यमान") && (Regex::new(&format!(r"दीप्य{}मान", US_UDATTA)).unwrap().is_match(&new_tok) || prov.contains("३.१.६७") || prov.contains("यक्")) {
                findings.push(AuditFinding { category: "known_false_svara_antipattern".into(), path: path.to_string(), line: ln.clone(), detail: "दीप् takes दिवादि श्यन् पा॰ ३.१.६९ (दी᳓प्यमान), not passive यक् पा॰ ३.१.६७".into() });
            }

            // weak RV/AV override
            let (weak, weak_detail) = is_citation_weak_for_override(counter, &old_tok, &prov);
            if weak {
                // also ensure it's vyat and meets non-paninian criteria as in Python
                let mentions: Vec<String> = re_tag_token().captures_iter(&prov).map(|c| c.get(1).unwrap().as_str().to_string()).collect();
                let mentioned: HashSet<String> = mentions.into_iter().collect();
                let rvav: HashSet<String> = ["RV","AV"].iter().map(|s| s.to_string()).collect();
                if is_arrow && !mentioned.is_empty() && mentioned.is_subset(&rvav) && !re_sutra_ref().is_match(&prov) && !re_dash_comm().is_match(&prov).unwrap_or(false) && !prov.contains("Weber") && !prov.contains("श्रीधरादि") && !prov.contains("मते") {
                    findings.push(AuditFinding { category: "weak_rv_av_override".into(), path: path.to_string(), line: ln.clone(), detail: weak_detail });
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
        let (mut file_findings, n_blocks) = audit_padapatha_markdown(
            &txt,
            &rel,
            vp_txt.as_deref(),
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
}
