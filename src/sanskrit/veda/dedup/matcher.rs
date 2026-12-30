//! Precision 5-gram inverted index and mantra/Brāhmaṇa matching guards for cross-Veda dedup
//! ported from `doc_curation_projects/veda/dedup/matcher.py`.

use std::collections::{BinaryHeap, HashMap, HashSet};
use std::cmp::Reverse;
use std::sync::OnceLock;

use fancy_regex::Regex as FRegex;
use regex::Regex;

use crate::sanskrit::accent::shatapatha_solver::fast_syllable_count;
use crate::sanskrit::veda::norm::{is_no_patha_bheda, normalize_phonetic};
use crate::scraping::misc_sites::titus::char_similarity;

fn re_prose_arthavada_cliche() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| {
        FRegex::new(
            r"(?:प्रति\s*तिष्ठति|प्रति\s*तिष्ठन्ति|प्रति\s*तिष्ठापयति|प्रत्यतिष्ठत्|(?:अव|(?<=[क-ह])व)\s*रुन्धे|(?:अ|(?<=[क-ह]))वरुन्धते|एव\s*वेद|असृजत|भवति|भवतः|भवन्ति|करोति|कुर्वन्ति|भविष्यति|भविष्यन्ति|साद्यन्ते|प्रतिगृह्णाति|अपक्रामति|अजायेताम्|अजायन्त|अवद्यति|असिञ्चत्|आसीत्|निर्वपेत्|आलभेत|जुहोति|जुह्वति|जुहुयात्|यजति|यजन्ति|यजते|दधाति|दधति|पधावति|उपधावति|परिगृह्णाति|खनति|गृह्णाति|समर्धयति|वदन्ति|अन्तरेति|प्रसूत्यै|समष्ट्यै|अभिजित्यै|अनवच्छित्त्यै|शान्त्यै|विजिती|इत्याह|कुर्वीत|लोकम्\s*एति|व्यार्ध्यत|अपतत्|ऽपतत्|अगच्छत्|वीर्यावत्तर|मन्यमानः|(?:^|\s)वै(?=\s|$)|(?:^|\s)वा\s+(?:एत|अय|इय|अधि|इद)|^(?:तस्मा(?:त्|द्)?|अथो?|अथ\s+यो)\s)",
        )
        .unwrap()
    })
}

fn re_accent_strip() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?s)\+\+\+.*?\+\+\+|[᳓᳙\u{0951}\u{0952}\*]|[\u{1cd0}-\u{1cff}\u{0951}-\u{0954}\u{a8e0}-\u{a8f1}\u{200c}\u{200d}\u{00b2}\u{00b3}\u{00b9}\u{2070}-\u{2079}]").unwrap())
}

fn re_brahmana_prose_cues() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(
            r"(?:ह\s+वै|तस्मा[द्त्]|स\s+यः|स\s+यदा|यदा?\s+वै|एतद्\s*वै|अथ\s+(?:खलु|एते|ह|वै)|जुहोति|भवति|भवन्ति|अभव[त्न्]|उवाच|होवाच|ब्रवीति|अब्रवी[द्त्]|इत्याह|आह|अकामयत|असृजत|अस्पर्धन्त|दधाति|आधत्ते|विजहाति|उपजगाम|अगच्छत्|अशकत|उदक्रामत्|अक्रामत्|प्राविशत्|प्रविशति|सम्पद्यते|सम्पद्यन्ते|प्रभवति)",
        )
        .unwrap()
    })
}

fn re_default_brahmana_prose_cues() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| {
        FRegex::new(
            r"वै(?![\u{0900}-\u{097f}])|(?<![\u{0900}-\u{097f}])(?:हि|ह|अथ|अथाह|उवाच|होवाच|तदाहुः|तद्यत्|तस्मा[द्त्]|भवति|भवन्ति|जुहोति|आह|ब्रूया[द्त्]|करोति|जायते|पश्यति|एवम्)(?![\u{0900}-\u{097f}])|(?:अब्रवी[द्त्]|अब्रुवन्|अभिषिञ्चति|अभिषिञ्चन्ति|अकामयत|सादयति|दधाति)(?![\u{0900}-\u{097f}])|वा\s+अ|ह्येत",
        )
        .unwrap()
    })
}

fn re_yajuh_formula_cues() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"(?:स्वाहा|स्वाहेति|स्वधा|स्वधेति|वषट्|वषडिति|नमः|उपयामगृहीतो|जुषताम्)(?:\s*[।॥\d०-९]*)?$").unwrap()
    })
}

#[derive(Debug, Clone)]
pub struct TargetEntry {
    pub corpus: String,
    pub kind: String,
    pub rel: String,
    pub vp: String,
    pub pb: String,
    pub vp_path: String,
    pub sarva_path: String,
    pub vp_url: String,
    pub sarva_url: String,
    pub combined_url: String,
    pub av_inline: bool,
    pub is_yantra_svara: bool,
    pub host_path: String,
    pub slot_key: String,
}

pub fn is_brahmana_corpus(corpus: &str) -> bool {
    matches!(corpus, "SB-M" | "SB-K" | "TB" | "TS" | "TA")
}

fn sbk_to_sbm_kandas(k: &str) -> &'static [&'static str] {
    match k {
        "01" => &["02"],
        "02" => &["01"],
        "03" => &["02", "11"],
        "04" => &["03"],
        "05" => &["04"],
        "06" => &["05"],
        "07" => &["05"],
        "08" => &["06", "07"],
        "09" => &["07"],
        "10" => &["08"],
        "11" => &["09", "08"],
        "12" => &["10"],
        "13" => &["11"],
        "14" => &["12"],
        "15" => &["13"],
        "16" => &["14"],
        "17" => &["14"],
        _ => &[],
    }
}

fn kanda_num(rel: &str) -> String {
    let first = rel.split('/').next().unwrap_or("").split('_').next().unwrap_or("");
    if !first.is_empty() && first.chars().all(|c| c.is_ascii_digit()) {
        if let Ok(n) = first.parse::<usize>() {
            return format!("{n:02}");
        }
    }
    String::new()
}

fn allow_brahmana_pair(src_corpus: &str, tgt_corpus: &str) -> bool {
    (matches!(src_corpus, "SB-M" | "SB-K") && is_brahmana_corpus(tgt_corpus))
        || (matches!(tgt_corpus, "SB-M" | "SB-K") && is_brahmana_corpus(src_corpus))
}

fn strip_markup_for_kind(vp_text: &str) -> String {
    let s1 = re_accent_strip().replace_all(vp_text, "");
    let s2 = FRegex::new(r"(?<=[\u{0900}-\u{097f}])-(?=[\u{0900}-\u{097f}])")
        .unwrap()
        .replace_all(&s1, "");
    let s3 = Regex::new(r"\[\[([^|\]]*)\|[^\]]*\]\]").unwrap().replace_all(&s2, "$1");
    let s4 = Regex::new(r"(?s)\+\+\+.*?\+\+\+|\[\^[^\]]+\]|\*\*|__|[*~]").unwrap().replace_all(&s3, " ");
    s4.trim().to_string()
}

fn safe_syl_cnt(line_s: &str) -> usize {
    let cl = Regex::new(r"(?:^|\s)ऽ").unwrap().replace_all(line_s, " अ").replace('ऽ', "अ");
    let cl = cl.trim();
    if cl.is_empty() {
        0
    } else {
        fast_syllable_count(cl)
    }
}

pub fn is_metrical_verse(vp_text: &str) -> bool {
    if vp_text.contains('—') || vp_text.contains('–') || vp_text.contains('?') || vp_text.contains('!') {
        return false;
    }
    let plain = strip_markup_for_kind(vp_text);
    let raw_lines: Vec<String> = plain
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect();
    if !(2..=6).contains(&raw_lines.len()) {
        return false;
    }
    if !Regex::new(r"॥\s*[०-९0-9\s\.\-]*॥?\s*$")
        .unwrap()
        .is_match(raw_lines.last().unwrap())
    {
        return false;
    }
    let re_end = Regex::new(r"[।॥०-९0-9]+$").unwrap();
    let lines: Vec<String> = raw_lines
        .iter()
        .map(|ln| re_end.replace(ln, "").trim().to_string())
        .collect();
    let joined = lines.join(" ");
    if FRegex::new(r"(?<![\u{0900}-\u{097f}])इति(?![\u{0900}-\u{097f}])")
        .unwrap()
        .is_match(&joined)
        .unwrap_or(false)
    {
        return false;
    }
    if re_brahmana_prose_cues().is_match(&joined)
        || re_default_brahmana_prose_cues().is_match(&joined).unwrap_or(false)
    {
        return false;
    }
    let re_av = Regex::new(r"(?:^|\s)ऽ").unwrap();
    let lines: Vec<String> = lines
        .into_iter()
        .map(|ln| re_av.replace_all(&ln, " अ").trim().to_string())
        .collect();
    let syl_counts: Vec<usize> = lines.iter().map(|ln| safe_syl_cnt(ln)).collect();
    let min_sc = *syl_counts.iter().min().unwrap_or(&0);
    let max_sc = *syl_counts.iter().max().unwrap_or(&0);
    if min_sc < 6 || (lines.len() == 2 && min_sc < 12) {
        return false;
    }
    if (max_sc as f64) / (min_sc.max(1) as f64) > 1.35 {
        return false;
    }
    let mut cands: Vec<Vec<String>> = vec![lines.clone()];
    if lines.len() == 2 {
        let mut halves = Vec::new();
        for ln in &lines {
            let ws: Vec<&str> = ln.split_whitespace().collect();
            if ws.len() < 2 {
                break;
            }
            let tot = safe_syl_cnt(ln);
            if (13..=26).contains(&tot) {
                let best_i = (1..ws.len())
                    .min_by_key(|&i| (safe_syl_cnt(&ws[..i].join(" ")) as isize * 2 - tot as isize).abs())
                    .unwrap_or(1);
                halves.push(ws[..best_i].join(" "));
                halves.push(ws[best_i..].join(" "));
            }
        }
        if halves.len() == 4 {
            cands.push(halves);
        }
    }
    for c in cands {
        let cs: Vec<usize> = c.iter().map(|x| safe_syl_cnt(x)).collect();
        if c.len() == 4
            && (cs.iter().all(|&n| (7..=9).contains(&n))
                || cs.iter().all(|&n| (10..=12).contains(&n))
                || cs.iter().all(|&n| (11..=13).contains(&n)))
        {
            return true;
        }
        if c.len() == 3 && cs.iter().all(|&n| (7..=9).contains(&n)) {
            return true;
        }
        if c.len() == 5 && cs.iter().all(|&n| (7..=9).contains(&n)) {
            return true;
        }
    }
    false
}

pub fn looks_prose_brahmana(vp_text: &str, pb_len: usize, summary: &str) -> bool {
    if summary.contains("ऋक्") {
        return false;
    }
    let lines_cnt = vp_text.trim().lines().filter(|l| !l.trim().is_empty()).count();
    let plain = re_accent_strip().replace_all(vp_text, "").trim().to_string();
    if lines_cnt >= 3 || ["स्वाहा", "स्वधा", "वषट्"].iter().any(|m| plain.contains(m)) {
        return false;
    }
    let collapsed = Regex::new(r"\s+").unwrap().replace_all(&plain, " ");
    pb_len < 120 && re_prose_arthavada_cliche().is_match(&collapsed).unwrap_or(false)
}

pub fn classify_unit_kind(vp_text: &str, summary: &str, default_brahmana: bool) -> &'static str {
    if summary.contains("ऋक्") {
        return "rk";
    }
    let plain = strip_markup_for_kind(vp_text);
    let lines_cnt = plain.lines().filter(|l| !l.trim().is_empty()).count();
    let norm_plain = Regex::new(r"\s+").unwrap().replace_all(&plain, " ").into_owned();
    let compact_len = Regex::new(r"\s+").unwrap().replace_all(&norm_plain, "").chars().count();
    if looks_prose_brahmana(vp_text, compact_len, summary) {
        return "brahmana";
    }
    let has_br = re_brahmana_prose_cues().is_match(&norm_plain);
    if has_br || (default_brahmana && re_default_brahmana_prose_cues().is_match(&norm_plain).unwrap_or(false)) {
        return "brahmana";
    }
    if re_yajuh_formula_cues().is_match(&norm_plain) && lines_cnt <= 2 {
        return "yajuh";
    }
    if default_brahmana {
        return if is_metrical_verse(vp_text) { "rk" } else { "brahmana" };
    }
    if lines_cnt >= 2 {
        "rk"
    } else {
        "yajuh"
    }
}

pub fn classify_match(
    vp_a: &str,
    pb_a: &str,
    vp_b: &str,
    pb_b: &str,
    allow_variant: bool,
    min_len_exact: usize,
    min_len_var: usize,
    min_ratio: f64,
    trust_consonants_as_exact: bool,
) -> (bool, f64, bool) {
    let la = pb_a.chars().count();
    let lb = pb_b.chars().count();
    let min_len = la.min(lb);
    if min_len < min_len_exact {
        return (false, 0.0, false);
    }
    if is_no_patha_bheda(vp_a, vp_b) || (trust_consonants_as_exact && pb_a == pb_b) {
        return (true, 1.0, true);
    }
    if !allow_variant || min_len < min_len_var {
        return (false, 0.0, false);
    }
    if la.abs_diff(lb) > 12usize.max((0.18 * min_len as f64) as usize) {
        return (false, 0.0, false);
    }
    let rat = if pb_a == pb_b { 1.0 } else { char_similarity(pb_a, pb_b) };
    if rat < min_ratio {
        return (false, rat, false);
    }
    let k = 14usize.min(la / 3).min(lb / 3);
    if k >= 6 {
        let pa: String = pb_a.chars().take(k).collect();
        let pb_p: String = pb_b.chars().take(k).collect();
        let sa: String = pb_a.chars().skip(la - k).collect();
        let sb_p: String = pb_b.chars().skip(lb - k).collect();
        if char_similarity(&pa, &pb_p) < 0.65 || char_similarity(&sa, &sb_p) < 0.65 {
            return (false, rat, false);
        }
    }
    (true, rat, false)
}

pub struct InvertedVedaIndex {
    pub entries: Vec<TargetEntry>,
    priority: HashMap<String, usize>,
    grams: HashMap<String, Vec<usize>>,
    pb_map: HashMap<String, Vec<usize>>,
    ent_prio: Vec<usize>,
    ent_kanda: Vec<String>,
    ent_is_brahmana: Vec<bool>,
    ent_len: Vec<usize>,
}

impl InvertedVedaIndex {
    pub fn new(entries: Vec<TargetEntry>, corpus_priority: &[&str]) -> Self {
        let priority = corpus_priority
            .iter()
            .enumerate()
            .map(|(i, c)| ((*c).to_string(), i))
            .collect();
        let mut idx = Self {
            entries: Vec::with_capacity(entries.len()),
            priority,
            grams: HashMap::new(),
            pb_map: HashMap::new(),
            ent_prio: Vec::with_capacity(entries.len()),
            ent_kanda: Vec::with_capacity(entries.len()),
            ent_is_brahmana: Vec::with_capacity(entries.len()),
            ent_len: Vec::with_capacity(entries.len()),
        };
        for e in entries {
            idx.add_entry(e);
        }
        idx
    }

    pub fn add_entry(&mut self, entry: TargetEntry) -> usize {
        let idx = self.entries.len();
        let pb_chars: Vec<char> = entry.pb.chars().collect();
        let p_len = pb_chars.len();
        self.pb_map.entry(entry.pb.clone()).or_default().push(idx);
        self.ent_prio.push(*self.priority.get(&entry.corpus).unwrap_or(&99));
        self.ent_kanda.push(kanda_num(&entry.rel));
        self.ent_len.push(p_len);
        let is_br = matches!(entry.kind.as_str(), "brahmana_combined" | "brahmana_2part")
            || (is_brahmana_corpus(&entry.corpus)
                && classify_unit_kind(&entry.vp, "", false) == "brahmana");
        self.ent_is_brahmana.push(is_br);
        if p_len >= 5 {
            for pos in 0..=(p_len - 5) {
                let g: String = pb_chars[pos..pos + 5].iter().collect();
                self.grams.entry(g).or_default().push(idx);
            }
        } else if !pb_chars.is_empty() {
            self.grams.entry(entry.pb.clone()).or_default().push(idx);
        }
        self.entries.push(entry);
        idx
    }

    fn align_rank(&self, src_corpus: &str, src_kanda: &str, ri: usize) -> usize {
        if src_kanda.is_empty() {
            return 1;
        }
        let ent = &self.entries[ri];
        let tk = &self.ent_kanda[ri];
        if tk.is_empty() {
            return 1;
        }
        if src_corpus == "SB-K" && ent.corpus == "SB-M" {
            return if sbk_to_sbm_kandas(src_kanda).contains(&tk.as_str()) { 0 } else { 1 };
        }
        if src_corpus == "SB-M" && ent.corpus == "SB-K" {
            return if sbk_to_sbm_kandas(tk).contains(&src_kanda) { 0 } else { 1 };
        }
        if src_corpus == ent.corpus {
            return if src_kanda == tk { 0 } else { 1 };
        }
        1
    }

    #[allow(clippy::too_many_arguments)]
    fn score_candidate(
        &self,
        ri: usize,
        vp: &str,
        pb: &str,
        src_summary: &str,
        src_corpus: &str,
        src_kanda: &str,
        src_prose: bool,
        src_is_brahmana_kind: bool,
        src_default_brahmana: bool,
        allow_variant: bool,
        require_variant_eligible: bool,
        exclude_path: &str,
        allow_target_variants_from_inline: bool,
        allow_self_static: bool,
    ) -> Option<(f64, bool, usize, usize)> {
        let ent = &self.entries[ri];
        let is_inline_like = matches!(ent.kind.as_str(), "inline" | "inline_vp_shared_sarva");
        if ent.corpus == src_corpus && !(allow_self_static && ent.kind != "inline") {
            return None;
        }
        if !exclude_path.is_empty() && (ent.vp_path == exclude_path || ent.host_path == exclude_path) {
            return None;
        }
        let brahmana_pair = allow_brahmana_pair(src_corpus, &ent.corpus);
        if src_prose && is_inline_like && !brahmana_pair {
            return None;
        }
        let is_rk_like = ent.kind == "rk_2part" || src_summary.contains("ऋक्");
        let ent_is_brahmana = brahmana_pair && (src_prose || src_is_brahmana_kind || self.ent_is_brahmana[ri]);
        let al = self.align_rank(src_corpus, src_kanda, ri);
        if matches!(src_corpus, "SB-M" | "SB-K")
            && matches!(ent.corpus.as_str(), "SB-M" | "SB-K")
            && src_corpus != ent.corpus
            && !src_kanda.is_empty()
            && ent_is_brahmana
            && src_default_brahmana
            && al != 0
        {
            return None;
        }
        let ent_allow_var = allow_variant
            && (ent_is_brahmana
                || !(src_prose
                    || (matches!(ent.kind.as_str(), "inline" | "inline_vp_shared_sarva" | "yajuh_combined")
                        && !allow_target_variants_from_inline
                        && !is_rk_like)));
        if require_variant_eligible && !ent_allow_var {
            return None;
        }
        let min_exact = if ent_is_brahmana {
            22
        } else if src_prose
            || (is_inline_like
                && matches!(src_corpus, "TB" | "TK" | "MS" | "KS")
                && ent.corpus != "VS-M"
                && !is_rk_like)
        {
            35
        } else {
            20
        };
        let min_var = if ent_is_brahmana { 35 } else { 30 };
        let min_rat = if ent_is_brahmana {
            if matches!(src_corpus, "SB-M" | "SB-K") && matches!(ent.corpus.as_str(), "SB-M" | "SB-K") {
                0.90
            } else {
                0.92
            }
        } else {
            0.88
        };
        let trust_cons = !ent.is_yantra_svara
            && ((src_corpus == "KS" && src_summary.contains("यन्त्र-स्वरः"))
                || (src_corpus == "AV-P"
                    && (src_summary.contains("यन्त्र-स्वरः")
                        || (!vp.contains('\u{1cd3}')
                            && !vp.contains('\u{1cd9}')
                            && !vp.contains("**")
                            && !vp.contains("+++")
                            && !vp.contains('…')))));
        let (matched, rat, eq) = classify_match(
            vp,
            pb,
            &ent.vp,
            &ent.pb,
            ent_allow_var,
            min_exact,
            min_var,
            min_rat,
            trust_cons,
        );
        if !matched {
            return None;
        }
        Some((rat, eq, self.ent_prio[ri], al))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn find_best(
        &self,
        vp: &str,
        src_summary: &str,
        src_corpus: &str,
        src_rel: &str,
        allow_variant: bool,
        exclude_path: &str,
        allow_target_variants_from_inline: bool,
        allow_self_static: bool,
    ) -> Option<(usize, f64, bool)> {
        let pb = normalize_phonetic(vp, false, true);
        let pb_chars: Vec<char> = pb.chars().collect();
        let l = pb_chars.len();
        if l < 20 {
            return None;
        }
        let src_prose = looks_prose_brahmana(vp, l, src_summary);
        let src_kanda = if src_rel.is_empty() { String::new() } else { kanda_num(src_rel) };
        let src_is_brahmana_kind = classify_unit_kind(vp, src_summary, false) == "brahmana";
        let src_default_brahmana = classify_unit_kind(vp, src_summary, true) == "brahmana";

        if let Some(pb_hits) = self.pb_map.get(&pb) {
            let mut exact_fast: Vec<(usize, usize, usize)> = Vec::new();
            let mut var_pb: Vec<(i64, usize, usize, usize)> = Vec::new();
            for &ri in pb_hits {
                let Some((rat, eq, prio, al)) = self.score_candidate(
                    ri,
                    vp,
                    &pb,
                    src_summary,
                    src_corpus,
                    &src_kanda,
                    src_prose,
                    src_is_brahmana_kind,
                    src_default_brahmana,
                    allow_variant,
                    false,
                    exclude_path,
                    allow_target_variants_from_inline,
                    allow_self_static,
                ) else {
                    continue;
                };
                if eq {
                    exact_fast.push((prio, al, ri));
                } else {
                    var_pb.push((-(rat * 10000.0).round() as i64, prio, al, ri));
                }
            }
            if !exact_fast.is_empty() {
                exact_fast.sort();
                return Some((exact_fast[0].2, 1.0, true));
            }
            if !var_pb.is_empty() {
                if !allow_variant {
                    return None;
                }
                var_pb.sort();
                return Some((var_pb[0].3, (-var_pb[0].0 as f64) / 10000.0, false));
            }
        }

        if !allow_variant || l < 30 {
            return None;
        }

        let max_delta = 12usize.max((0.22 * l as f64) as usize);
        let step = if l <= 45 { 1 } else { 1usize.max((l - 5) / 40) };
        let mut seen_grams = HashSet::new();
        let mut uniq_grams = Vec::new();
        let limit_pos = 1usize.max(l.saturating_sub(4));
        for pos in (0..limit_pos).step_by(step) {
            let end = (pos + 5).min(l);
            let g: String = pb_chars[pos..end].iter().collect();
            if seen_grams.insert(g.clone()) {
                uniq_grams.push(g);
            }
        }
        let mut non_empty: Vec<&Vec<usize>> = uniq_grams
            .iter()
            .filter_map(|g| self.grams.get(g))
            .collect();
        let rare: Vec<&Vec<usize>> = non_empty.iter().copied().filter(|p| p.len() <= 1000).collect();
        let probes: Vec<&Vec<usize>> = if rare.len() >= 6 {
            rare.into_iter().take(36).collect()
        } else {
            non_empty.sort_by_key(|p| p.len());
            non_empty.into_iter().take(36).collect()
        };
        if probes.is_empty() {
            return None;
        }
        let mut cands: HashMap<usize, usize> = HashMap::new();
        for posting in &probes {
            for &ri in *posting {
                *cands.entry(ri).or_default() += 1;
            }
        }
        if cands.is_empty() {
            return None;
        }
        let min_grams = 2usize.max(probes.len() / 4);
        let mut heap: BinaryHeap<Reverse<(usize, isize, isize, usize)>> = BinaryHeap::new();
        for (ri, cnt) in cands {
            if cnt >= min_grams && self.ent_len[ri].abs_diff(l) <= max_delta {
                let item = (cnt, -(self.ent_prio[ri] as isize), -(ri as isize), ri);
                heap.push(Reverse(item));
                if heap.len() > 48 {
                    heap.pop();
                }
            }
        }
        if heap.is_empty() {
            return None;
        }
        let mut top: Vec<(usize, isize, isize, usize)> = heap.into_iter().map(|r| r.0).collect();
        top.sort_by(|a, b| b.cmp(a));
        let mut var_hits: Vec<(i64, usize, usize, usize)> = Vec::new();
        for (_, _, _, ri) in top {
            let Some((rat, _, prio, al)) = self.score_candidate(
                ri,
                vp,
                &pb,
                src_summary,
                src_corpus,
                &src_kanda,
                src_prose,
                src_is_brahmana_kind,
                src_default_brahmana,
                allow_variant,
                true,
                exclude_path,
                allow_target_variants_from_inline,
                allow_self_static,
            ) else {
                continue;
            };
            var_hits.push((-(rat * 10000.0).round() as i64, prio, al, ri));
        }
        if !var_hits.is_empty() {
            var_hits.sort();
            return Some((var_hits[0].3, (-var_hits[0].0 as f64) / 10000.0, false));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_rk_yajuh_brahmana_and_matches_index() {
        assert_eq!(classify_unit_kind("स्वाहा ॥", "", false), "yajuh");
        assert_eq!(classify_unit_kind("तस्माद्यजमानो जुहोति", "", false), "brahmana");
        let vp1 = "अग्निमीळे पुरोहितं यज्ञस्य देवमृत्विजम् । होतारं रत्नधातमम् ॥ १ ॥";
        let pb1 = normalize_phonetic(vp1, false, true);
        let entry = TargetEntry {
            corpus: "RV".into(),
            kind: "rk_2part".into(),
            rel: "01/001/01.md".into(),
            vp: vp1.into(),
            pb: pb1,
            vp_path: "/tmp/vp.md".into(),
            sarva_path: "/tmp/sarva.md".into(),
            vp_url: "/vedAH_Rk/shAkalam/saMhitA/vishvAsa-prastutiH/01/001/01.md".into(),
            sarva_url: "/vedAH_Rk/shAkalam/saMhitA/sarvASh_TIkAH/01/001/01.md".into(),
            combined_url: String::new(),
            av_inline: false,
            is_yantra_svara: false,
            host_path: String::new(),
            slot_key: String::new(),
        };
        let idx = InvertedVedaIndex::new(vec![entry], &["RV"]);
        let hit = idx.find_best(vp1, "", "TS", "01/01.md", true, "", false, false);
        assert!(hit.is_some());
        let (ent_i, ratio, exact) = hit.unwrap();
        assert_eq!(ent_i, 0);
        assert!((ratio - 1.0).abs() < 1e-6);
        assert!(exact);
    }
}
