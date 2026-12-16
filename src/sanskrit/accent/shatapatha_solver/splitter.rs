//! Clean VP builder & Vedic Sandhi-Inverting Word-Lattice DP Splitter.

use fancy_regex::Regex as FRegex;
use md_curation::content_processor::{details::common as details_common, section_helper};
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use super::{
    deva_to_slp, fast_syllable_count, is_valid_compound_hyphenation, never_hyphenate_words,
    normalize_lookup_key, pause_norm_slp, repair_visvara_quote_iti, seq_ratio, slp_to_deva,
    upasarga_slp_to_deva, KandikaCluster, UnifiedVedicLexicon,
};
use crate::sanskrit::accent::kosha::kosha_get_slp;
use crate::sanskrit::accent::provenance::{collect_include_leaf_blocks, extract_js_include_url};
use crate::sanskrit::accent::reconciler::{clean_vs_summary, find_js_include_spans, has_us_accents};
use crate::sanskrit::accent::sandhi_check::{to_norm_slp, verify_mantra_sandhi};
use crate::sanskrit::accent::shatapatha::{
    normalize_sb_orthography, strip_shri_pratika, strip_weber_footnotes,
};
use crate::sanskrit::accent::validator::simplex_tinanta_allowlist;

pub const SLP_VOWELS: &str = "aAiIuUfFxXeEoO";

pub(crate) fn is_slp_vowel(c: char) -> bool {
    SLP_VOWELS.contains(c)
}

pub(crate) fn inv_vowel_sandhi(sv: char) -> Option<&'static [(&'static str, &'static str)]> {
    match sv {
        'A' => Some(&[
            ("a", "a"),
            ("a", "A"),
            ("A", "a"),
            ("A", "A"),
            ("AH", "a"),
            ("AH", "A"),
        ]),
        'I' => Some(&[("i", "i"), ("i", "I"), ("I", "i"), ("I", "I")]),
        'U' => Some(&[("u", "u"), ("u", "U"), ("U", "u"), ("U", "U")]),
        'F' => Some(&[("f", "f")]),
        'e' => Some(&[("a", "i"), ("a", "I"), ("A", "i"), ("A", "I"), ("e", "a")]),
        'o' => Some(&[
            ("a", "u"),
            ("a", "U"),
            ("A", "u"),
            ("A", "U"),
            ("aH", "a"),
            ("o", "a"),
        ]),
        'E' => Some(&[("a", "e"), ("a", "E"), ("A", "e"), ("A", "E")]),
        'O' => Some(&[("a", "o"), ("a", "O"), ("A", "o"), ("A", "O")]),
        _ => None,
    }
}

pub(crate) fn pronominal_never_split_slp() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| {
        [
            "etat", "etad", "etam", "etAn", "etAH", "etA", "etAm", "etABiH", "etAByaH", "etAByAm",
            "etena", "etasmAt", "etasmE", "etasya", "etasmin", "etAni", "ete", "etayA", "etasyE",
            "etasyAH", "etasyAm", "etayoH", "eteByaH", "etezAm", "etezu", "ezaH", "ezA", "eza",
            "enam", "enAm", "enAn", "enAni", "ene", "enayoH", "eva", "evam", "evaM", "ekaH", "ekA",
            "ekam", "ekena", "ekasya", "ekasmAt", "ekasmE", "ekasmin", "eke", "prARaH", "prARa",
            "prARam",
        ]
        .into_iter()
        .collect()
    })
}

pub const VEDIC_FINITE_ENDINGS_SLP: &[&str] = &[
    "ati", "ate", "anti", "ante", "asi", "ase", "Ami", "AmaH", "Amahe", "AmahE", "atu", "atAm",
    "antu", "antAm", "asva", "aDvam", "Ani", "et", "eta", "eyuH", "eran", "It", "yAt", "yAm",
    "yAma", "sya", "syati", "syate", "syanti", "syante", "syAmi", "syAmaH", "noti", "nute",
    "nuvanti", "nAti", "nIte", "nanti", "RAti", "RIte", "Ranti", "Ite", "Iyate", "Iyante", "yate",
    "yante", "aH", "at", "an", "ata", "anta", "An", "Am", "Aha", "AhuH", "uvAca", "UcuH",
    "cakAra", "baBUva", "dadfSuH", "rarakzuH", "viduH", "mene", "Sete", "Serate", "jagAma",
    "daduH", "daDuH", "tasTuH", "IDe", "iDe", "eDe", "Ihe", "Ize", "Iqe", "Uce", "ire", "Aste",
    "Asate",
];

fn deva_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[\u{0905}-\u{0939}\u{0950}]").unwrap())
}

fn collect_sb_part_blocks(part: &str, hugo_base_dir: &str) -> Vec<(String, String)> {
    let inc_spans = find_js_include_spans(part);
    let mut pieces: Vec<(usize, Vec<(String, String)>)> = details_common::parse_details(
        part, None, false, true, false, true,
    )
    .unwrap_or_default()
    .into_iter()
    .map(|b| (b.start, vec![(b.title, b.body)]))
    .collect();

    let cmap = md_curation::charmap::CharMap::new(part);
    for (a, b) in inc_spans {
        let a_b = cmap.byte_index(a);
        let b_b = cmap.byte_index(b);
        let mut inc_blks: Vec<(String, String)> = Vec::new();
        if let Some(rel_gt) = part[a_b..].find('>') {
            if let Some(u) = extract_js_include_url(&part[a_b..a_b + rel_gt + 1]) {
                for (ih, ib, su) in collect_include_leaf_blocks(&u, hugo_base_dir, 0) {
                    if !(ih.starts_with("विश्वास-प्रस्तुतिः") && su.contains("/sarvASh_TIkAH/")) {
                        inc_blks.push((ih, ib.trim().to_string()));
                    }
                }
            }
        }
        if inc_blks.is_empty() {
            let sub = &part[a_b..b_b];
            let rec_blks =
                details_common::parse_details(sub, None, false, false, false, false).unwrap_or_default();
            let vp_outer = rec_blks
                .iter()
                .find(|blk| clean_vs_summary(&blk.title).starts_with("विश्वास-प्रस्तुतिः"));
            if let Some(vp) = vp_outer {
                inc_blks.push((clean_vs_summary(&vp.title), vp.body.clone()));
            }
            for blk in details_common::parse_details(sub, None, false, false, false, true).unwrap_or_default() {
                if vp_outer.is_none_or(|vp| blk.start != vp.start) {
                    inc_blks.push((blk.title, blk.body));
                }
            }
        }
        if !inc_blks.is_empty() {
            pieces.push((a, inc_blks));
        }
    }
    pieces.sort_by_key(|x| x.0);
    pieces.into_iter().flat_map(|(_, grp)| grp).collect()
}

pub fn parse_sb_markdown_clusters(
    markdown_text: &str,
    hugo_base_dir: Option<&str>,
) -> Vec<KandikaCluster> {
    let hdir = hugo_base_dir.unwrap_or("/home/vvasuki/gitland/vishvAsa");
    let mut clusters = Vec::new();
    let (_, secs) = section_helper::split_preamble_and_raw_sections(
        markdown_text, 2, None, None, true, false, false, true,
    )
    .unwrap_or_default();

    for sec in secs {
        let heading = sec.normalized_title();
        if heading.is_empty() {
            continue;
        }
        let blocks = collect_sb_part_blocks(&sec.raw, hdir);
        let vp_indices: Vec<usize> = blocks
            .iter()
            .enumerate()
            .filter(|(_, (h, _))| h.starts_with("विश्वास-प्रस्तुतिः"))
            .map(|(i, _)| i)
            .collect();
        if !vp_indices.is_empty() {
            for (sub_idx, &start_i) in vp_indices.iter().enumerate() {
                let end_i = vp_indices.get(sub_idx + 1).copied().unwrap_or(blocks.len());
                let (ref vp_sum, ref vp_body) = blocks[start_i];
                let mut cl = KandikaCluster {
                    heading: heading.clone(),
                    sub_idx,
                    vp_summary: vp_sum.clone(),
                    vp_body: vp_body.clone(),
                    is_already_us: has_us_accents(vp_body),
                    mula_header: "मूलम् - श्रीधरादि".to_string(),
                    ..Default::default()
                };
                for (bh, bb) in &blocks[start_i + 1..end_i] {
                    if bh == "मूलम् - Weber" && cl.weber.is_empty() {
                        cl.weber = bb.clone();
                    } else if bh == "मूलम् - श्रीधरादि" && cl.shri.is_empty() {
                        cl.shri = bb.clone();
                        cl.mula_header = bh.clone();
                    } else if bh == "मूलम्" && cl.shri.is_empty() {
                        cl.shri = bb.clone();
                        cl.mula_header = bh.clone();
                    } else if bh.starts_with("मूलम् - विस्वरम्")
                        && !bh.contains("काण्व")
                        && cl.visvara.is_empty()
                    {
                        cl.visvara = bb.clone();
                    } else if bh.starts_with("सायणः") && !bh.contains("काण्व") && cl.sayana.is_empty() {
                        cl.sayana = bb.clone();
                    } else if bh == "हरिस्वामी" && cl.harisvami.is_empty() {
                        cl.harisvami = bb.clone();
                    } else if bh == "Eggeling" && cl.eggeling.is_empty() {
                        cl.eggeling = bb.clone();
                    } else if bh == "C R Swaminathan" && cl.swaminathan.is_empty() {
                        cl.swaminathan = bb.clone();
                    }
                }
                clusters.push(cl);
            }
        } else if let Some(mula_idx) = blocks.iter().position(|(h, _)| h == "मूलम्") {
            let mut cl = KandikaCluster {
                heading: heading.clone(),
                sub_idx: 0,
                vp_summary: "विश्वास-प्रस्तुतिः".to_string(),
                shri: blocks[mula_idx].1.clone(),
                mula_header: "मूलम्".to_string(),
                ..Default::default()
            };
            for (bh, bb) in &blocks[mula_idx + 1..] {
                if bh == "C R Swaminathan" && cl.swaminathan.is_empty() {
                    cl.swaminathan = bb.clone();
                } else if bh == "सायणः" && cl.sayana.is_empty() {
                    cl.sayana = bb.clone();
                } else if bh == "हरिस्वामी" && cl.harisvami.is_empty() {
                    cl.harisvami = bb.clone();
                } else if bh == "Eggeling" && cl.eggeling.is_empty() {
                    cl.eggeling = bb.clone();
                }
            }
            clusters.push(cl);
        }
    }
    clusters
}

fn strip_visvara_preamble(visvara: &str, ref_clean: &str) -> String {
    let s = Regex::new(r"(?m)^\[\^[^\]]+\]:.*$").unwrap().replace_all(visvara, "");
    let s = Regex::new(r"\[\^[^\]]+\]").unwrap().replace_all(&s, "").replace("**", "");
    let s = Regex::new(r"\([^)]*[०-९\d][^)]*\)").unwrap().replace_all(&s, "");
    let s = Regex::new(r"॥\s*[०-९\d]+\s*॥\s*$").unwrap().replace(&s.trim(), "॥");
    let s = Regex::new(r"\s*[०-९\d]+\s*॥\s*$").unwrap().replace(&s.trim(), " ॥").trim().to_string();

    let ref_slp = to_norm_slp(ref_clean);
    if ref_slp.is_empty() {
        return s;
    }
    let anchor: String = ref_slp.chars().take(8).collect();
    if to_norm_slp(&s).starts_with(&anchor) {
        return s;
    }
    for m in Regex::new(r"(?:\n|[।॥])\s*").unwrap().find_iter(&s) {
        if m.end() < s.len() {
            let cand = s[m.end()..].trim();
            if to_norm_slp(cand).starts_with(&anchor) {
                return cand.to_string();
            }
        }
    }
    s
}

fn restore_visvara_visarga_sandhi(text: &str) -> String {
    let gap = r#"["“”'‘’]?\s*[-—–]?\s*["“”'‘’]?\s*"#;
    let r1 = FRegex::new(&format!(r"ाः{gap}(?=[अआइईउऊऋएऐओऔ])")).unwrap();
    let r2 = FRegex::new(&format!(r"([\u{{0915}}-\u{{0939}}\u{{093c}}])ः{gap}अ")).unwrap();
    let r3 = FRegex::new(&format!(r"([\u{{0915}}-\u{{0939}}\u{{093c}}])ः{gap}(?=[आइईउऊऋएऐओऔ])")).unwrap();
    let r4 = FRegex::new(&format!(r"([िीुूृेैोौ])ः{gap}(?=[अआइईउऊऋएऐओऔ])")).unwrap();
    let s = r1.replace_all(text, "ा ");
    let s = r2.replace_all(&s, "${1}ो ऽ");
    let s = r3.replace_all(&s, "${1} ");
    r4.replace_all(&s, "${1}र् ").into_owned()
}

pub fn clean_shri_geminates(text: &str) -> String {
    text.replace("व्व", "व")
}

pub fn clean_visvara_for_sandhi(visvara: &str, ref_clean: &str) -> String {
    if visvara.is_empty() {
        return String::new();
    }
    let v_trim = strip_visvara_preamble(visvara, ref_clean);
    let v_trim = Regex::new(r"['‘’]").unwrap().replace_all(&v_trim, " ");
    normalize_sb_orthography(&v_trim)
}

fn prefer_ws_nasal_spelling(v_clean: &str, w_clean: &str, s_clean: &str) -> String {
    let tok_re = Regex::new(r"[\u{0900}-\u{0963}\u{0971}-\u{097f}]+").unwrap();
    let ws_joined = sanscript::accent::strip_accents(&format!("{w_clean} {s_clean}"));
    let ws_tokens: HashSet<String> = tok_re.find_iter(&ws_joined).map(|m| m.as_str().to_string()).collect();
    if ws_tokens.is_empty() {
        return v_clean.to_string();
    }
    let nasal_re = FRegex::new(r"ं(?=[कखगघचछजझटठडढतथदधपफबभ])").unwrap();
    tok_re
        .replace_all(v_clean, |caps: &regex::Captures| {
            let tok = &caps[0];
            if !tok.contains('ं') {
                return tok.to_string();
            }
            let alt = nasal_re
                .replace_all(tok, |mc: &fancy_regex::Captures| {
                    let pos = mc.get(0).unwrap().end();
                    let next_c = tok[pos..].chars().next().unwrap_or('क');
                    if "कखगघ".contains(next_c) {
                        "ङ्"
                    } else if "चछजझ".contains(next_c) {
                        "ञ्"
                    } else if "टठडढ".contains(next_c) {
                        "ण्"
                    } else if "तथदध".contains(next_c) {
                        "न्"
                    } else {
                        "म्"
                    }
                })
                .into_owned();
            if ws_tokens.contains(&alt) {
                alt
            } else {
                tok.to_string()
            }
        })
        .into_owned()
}

pub fn format_vp_clauses(text: &str) -> String {
    let s = FRegex::new(r"(?<=[\u{0900}-\u{097f}])-(?=\s)").unwrap().replace_all(text, " —");
    let s = FRegex::new(r"(?<=\s)-(?=[\u{0900}-\u{097f}])").unwrap().replace_all(&s, "— ");
    let s = FRegex::new(r"([\u{0915}-\u{0939}]\u{094d})(?=[\u{0905}-\u{0914}])").unwrap().replace_all(&s, "${1} ");
    let s = Regex::new(r"\s+").unwrap().replace_all(&s, " ").trim().to_string();
    let s = FRegex::new(r"\s*।\s*(?!$)").unwrap().replace_all(&s, " ।  \n");
    let s = FRegex::new(r"\s*॥\s*(?!$)").unwrap().replace_all(&s, " ॥  \n");
    Regex::new(r"[ \t]+\n").unwrap().replace_all(&s, "  \n").trim().to_string()
}

pub fn build_clean_vp_base(weber: &str, shri: &str, visvara: &str) -> (String, String) {
    let mut w_clean = if !weber.is_empty() {
        normalize_sb_orthography(&strip_weber_footnotes(weber))
    } else {
        String::new()
    };
    let s_clean = if !shri.is_empty() {
        clean_shri_geminates(&normalize_sb_orthography(&strip_shri_pratika(shri)))
    } else {
        String::new()
    };
    if w_clean.starts_with("ॐ॥") && !s_clean.is_empty() && !s_clean.starts_with('ॐ') {
        w_clean = w_clean["ॐ॥".len()..].trim().to_string();
    }
    let n_w = if w_clean.is_empty() { 0 } else { fast_syllable_count(&w_clean) };
    let n_s = if s_clean.is_empty() { 0 } else { fast_syllable_count(&s_clean) };
    let wp_n = if w_clean.is_empty() { String::new() } else { pause_norm_slp(&to_norm_slp(&w_clean)) };
    let sp_n = if s_clean.is_empty() { String::new() } else { pause_norm_slp(&to_norm_slp(&s_clean)) };

    let ref_clean = if !w_clean.is_empty() { &w_clean } else { &s_clean };
    let mut vp_n = String::new();
    if !visvara.is_empty() {
        let mut v_trim = strip_visvara_preamble(visvara, ref_clean);
        v_trim = restore_visvara_visarga_sandhi(&repair_visvara_quote_iti(&v_trim));
        let bad_quote_iti = Regex::new(r#"[ेोैौािीुू]["”’']\s*[-—–]?\s*इति"#).unwrap().is_match(&v_trim);
        let bad_aa = Regex::new(r"ा\s*ऽ").unwrap().is_match(&v_trim);
        let has_bad = v_trim.contains("ऽऽ") || bad_aa || bad_quote_iti;
        let v_trim2 = Regex::new(r#"["“”'‘’]"#).unwrap().replace_all(&v_trim, " ");
        let v_clean = prefer_ws_nasal_spelling(&normalize_sb_orthography(&v_trim2), &w_clean, &s_clean);
        let n_v = fast_syllable_count(&v_clean);
        if !v_clean.is_empty() {
            vp_n = pause_norm_slp(&to_norm_slp(&v_clean));
        }
        let ws_agree = !wp_n.is_empty() && !sp_n.is_empty() && (wp_n == sp_n || seq_ratio(&wp_n, &sp_n) >= 0.996);
        if !has_bad && n_v > 0 && (n_v == n_w || n_v == n_s) {
            let sim_w = if !vp_n.is_empty() && !wp_n.is_empty() { seq_ratio(&vp_n, &wp_n) } else { 0.0 };
            let sim_s = if !vp_n.is_empty() && !sp_n.is_empty() { seq_ratio(&vp_n, &sp_n) } else { 0.0 };
            let v_matches_ws = !ws_agree || vp_n == wp_n || vp_n == sp_n || sim_w.max(sim_s) >= 0.996;
            if v_matches_ws && (vp_n == wp_n || vp_n == sp_n || sim_w.max(sim_s) >= 0.985) {
                return (format_vp_clauses(&v_clean), "visvara".to_string());
            }
        }
    }

    if !w_clean.is_empty() && !s_clean.is_empty() {
        let ocr_pen = |txt: &str| -> f64 {
            let mut pen = 0.0;
            if FRegex::new(r"ह्(?:\s|[।॥]|$)").unwrap().is_match(txt).unwrap_or(false) {
                pen += 0.05;
            }
            if Regex::new(r"श्कशक|त्तत|चकृ").unwrap().is_match(txt) {
                pen += 0.03;
            }
            pen
        };
        let w_sc = (if !vp_n.is_empty() { seq_ratio(&wp_n, &vp_n) } else { 0.99 }) - ocr_pen(&w_clean);
        let s_sc = (if !vp_n.is_empty() { seq_ratio(&sp_n, &vp_n) } else { 0.98 }) - ocr_pen(&s_clean);
        if s_sc > w_sc + 0.004 {
            let s_fmt = FRegex::new(r"॥\s*(?=.+॥)").unwrap().replace_all(&s_clean, " । ");
            return (format_vp_clauses(&s_fmt), "shri".to_string());
        }
    }
    if !w_clean.is_empty() {
        let w_fmt = FRegex::new(r"॥\s*(?=.+॥)").unwrap().replace_all(&w_clean, " । ");
        return (format_vp_clauses(&w_fmt), "weber".to_string());
    }
    let s_fmt = if weber.is_empty() && visvara.is_empty() {
        Regex::new(r"॥\s*[०-९\d]+\s*॥\s*$").unwrap().replace(s_clean.trim(), "॥").into_owned()
    } else {
        s_clean
    };
    let s_fmt2 = FRegex::new(r"॥\s*(?=.+॥)").unwrap().replace_all(&s_fmt, " । ");
    (format_vp_clauses(&s_fmt2), "shri".to_string())
}

pub fn peel_one_upasarga_slp_all(slp_w: &str, pf: &str) -> Vec<String> {
    let mut cands = Vec::new();
    if pf == "sam" {
        for p_surf in ["sam", "saM", "san", "saN", "saY", "saR"] {
            if let Some(rest) = slp_w.strip_prefix(p_surf) {
                if rest.len() >= 2 {
                    cands.push(rest.to_string());
                }
            }
        }
    } else if pf == "ut" {
        for p_surf in ["ut", "ud", "uc", "uj", "uw", "uq", "un", "ul"] {
            if let Some(rest) = slp_w.strip_prefix(p_surf) {
                if rest.len() >= 2 {
                    cands.push(rest.to_string());
                    if p_surf == "uc" && rest.starts_with('C') {
                        cands.push(format!("S{}", &rest[1..]));
                    }
                    if p_surf == "ud" && rest.starts_with('D') {
                        cands.push(format!("h{}", &rest[1..]));
                    }
                    if p_surf == "ut" && (rest.starts_with('t') || rest.starts_with('T')) {
                        cands.push(format!("s{rest}"));
                    }
                }
            }
        }
    } else if matches!(pf, "niH" | "duH") {
        let base = &pf[..pf.len() - 1];
        for suf in ["r", "s", "S", "z", "H"] {
            let p_surf = format!("{base}{suf}");
            if let Some(rest) = slp_w.strip_prefix(&p_surf) {
                if rest.len() >= 2 {
                    cands.push(rest.to_string());
                }
            }
        }
        if pf == "niH" && slp_w.starts_with("nIr") && slp_w.len() > 4 {
            cands.push(slp_w[2..].to_string());
        }
    } else if pf == "A" {
        if let Some(rest) = slp_w.strip_prefix('A') {
            if rest.len() >= 2 {
                cands.push(rest.to_string());
                cands.push(format!("a{rest}"));
                cands.push(format!("A{rest}"));
            }
        } else if let Some(rest) = slp_w.strip_prefix('e') {
            if rest.len() >= 2 {
                cands.push(format!("i{rest}"));
                cands.push(format!("I{rest}"));
            }
        } else if let Some(rest) = slp_w.strip_prefix('o') {
            if rest.len() >= 2 {
                cands.push(format!("u{rest}"));
                cands.push(format!("U{rest}"));
            }
        } else if let Some(rest) = slp_w.strip_prefix('E') {
            if rest.len() >= 2 {
                cands.push(format!("e{rest}"));
                cands.push(format!("E{rest}"));
            }
        }
    } else if pf.ends_with('a') || pf.ends_with('A') {
        let stem = &pf[..pf.len() - 1];
        if let Some(rest) = slp_w.strip_prefix(pf) {
            if rest.len() >= 2 {
                cands.push(rest.to_string());
                if matches!(pf, "pra" | "parA") && rest.starts_with('R') {
                    cands.push(format!("n{}", &rest[1..]));
                }
            }
        }
        if let Some(after_stem) = slp_w.strip_prefix(stem) {
            if after_stem.len() >= 3 {
                let v = after_stem.chars().next().unwrap();
                let tail = &after_stem[v.len_utf8()..];
                match v {
                    'A' => {
                        cands.push(format!("a{tail}"));
                        cands.push(format!("A{tail}"));
                    }
                    'e' => {
                        cands.push(format!("i{tail}"));
                        cands.push(format!("I{tail}"));
                    }
                    'o' => {
                        cands.push(format!("u{tail}"));
                        cands.push(format!("U{tail}"));
                    }
                    'E' => {
                        cands.push(format!("e{tail}"));
                        cands.push(format!("E{tail}"));
                    }
                    'O' => {
                        cands.push(format!("o{tail}"));
                        cands.push(format!("O{tail}"));
                    }
                    'a' if tail.starts_with('r') => {
                        cands.push(format!("f{}", &tail[1..]));
                    }
                    _ => {}
                }
            }
        }
    } else if pf.ends_with('i') || pf.ends_with('u') {
        let last_v = pf.chars().last().unwrap();
        let stem = &pf[..pf.len() - 1];
        let semi = if last_v == 'i' { 'y' } else { 'v' };
        let long_v = if last_v == 'i' { 'I' } else { 'U' };
        if let Some(rest) = slp_w.strip_prefix(pf) {
            if rest.len() >= 2 {
                cands.push(rest.to_string());
                if rest.starts_with('z') {
                    cands.push(format!("s{}", &rest[1..]));
                    if rest.starts_with("zw") {
                        cands.push(format!("st{}", &rest[2..]));
                    }
                    if rest.starts_with("zW") {
                        cands.push(format!("sT{}", &rest[2..]));
                    }
                }
                if pf == "pari" && rest.starts_with('R') {
                    cands.push(format!("n{}", &rest[1..]));
                }
            }
        }
        let stem_semi = format!("{stem}{semi}");
        if let Some(rest) = slp_w.strip_prefix(&stem_semi) {
            if rest.len() >= 2 && rest.chars().next().is_some_and(is_slp_vowel) {
                cands.push(rest.to_string());
            }
        }
        let stem_long = format!("{stem}{long_v}");
        if let Some(rest) = slp_w.strip_prefix(&stem_long) {
            if rest.len() >= 2 {
                cands.push(format!("{last_v}{rest}"));
                cands.push(format!("{long_v}{rest}"));
            }
        }
    }

    let mut uniq = Vec::new();
    let mut seen = HashSet::new();
    for c in cands {
        if seen.insert(c.clone()) {
            uniq.push(c);
        }
    }
    uniq
}

fn peel_one_upasarga_slp_best(
    slp_w: &str,
    pf: &str,
    is_last_prefix: bool,
    lex: &UnifiedVedicLexicon,
    expect_krt: bool,
) -> Option<String> {
    let uniq = peel_one_upasarga_slp_all(slp_w, pf);
    if uniq.is_empty() {
        return None;
    }
    if !is_last_prefix {
        return Some(uniq[0].clone());
    }
    let mut best_cand: Option<String> = None;
    let mut best_score = -1i64;
    for c in uniq {
        let mut sc = 0i64;
        let ents = kosha_get_slp(&c);
        if expect_krt {
            if ents
                .iter()
                .any(|e| matches!(e, vidyut_kosha::entries::PadaEntry::Subanta(_)))
            {
                sc += 100;
            }
        } else if ents.iter().any(|e| {
            matches!(e, vidyut_kosha::entries::PadaEntry::Tinanta(t) if t.dhatu().prefixes().is_empty())
        }) {
            sc += 100;
        }
        let c_m = super::slp_homorganic_to_anusvara(&c);
        let vc = lex
            .slp_vocab
            .get(&c)
            .or_else(|| lex.slp_vocab.get(&c_m))
            .copied()
            .unwrap_or(0);
        if vc > 0 {
            sc += 20 + vc.min(50);
        }
        if c.starts_with(['n', 's', 'e', 'o', 'a', 'i', 'u']) {
            sc += 2;
        }
        if sc > best_score {
            best_score = sc;
            best_cand = Some(c);
        }
    }
    best_cand
}

pub fn split_by_prefix_list(
    slp_w: &str,
    prefixes: &[String],
    lex: &UnifiedVedicLexicon,
    expect_krt: bool,
) -> Option<Vec<String>> {
    if prefixes.is_empty() {
        return None;
    }
    let mut norm_pfs = Vec::with_capacity(prefixes.len());
    for pf in prefixes {
        let pf_norm = match pf.as_str() {
            "AN" => "A",
            "ud" => "ut",
            "nir" | "nis" => "niH",
            "dur" | "dus" => "duH",
            other => other,
        };
        let upa_deva = upasarga_slp_to_deva(pf).or_else(|| upasarga_slp_to_deva(pf_norm))?;
        norm_pfs.push((pf_norm, upa_deva));
    }
    let orig_deva = slp_to_deva(slp_w);

    fn dfs(
        idx: usize,
        cur_slp: &str,
        norm_pfs: &[(&str, &str)],
        lex: &UnifiedVedicLexicon,
        expect_krt: bool,
    ) -> Option<String> {
        let (pf_norm, _) = norm_pfs[idx];
        if idx + 1 == norm_pfs.len() {
            let rem = peel_one_upasarga_slp_best(cur_slp, pf_norm, true, lex, expect_krt)?;
            return if rem.len() >= 2 { Some(rem) } else { None };
        }
        let mut all_rems = peel_one_upasarga_slp_all(cur_slp, pf_norm);
        if all_rems.is_empty() {
            return None;
        }
        let nxt_c = norm_pfs[idx + 1].0.chars().next().unwrap_or('a');
        all_rems.sort_by_key(|r| if r.starts_with(nxt_c) { 0 } else { 1 });
        for r in all_rems {
            if r.len() < 3 {
                continue;
            }
            if let Some(res) = dfs(idx + 1, &r, norm_pfs, lex, expect_krt) {
                return Some(res);
            }
        }
        None
    }

    let verb_slp = dfs(0, slp_w, &norm_pfs, lex, expect_krt)?;
    if verb_slp.len() < 2 {
        return None;
    }
    let mut cands: Vec<String> = norm_pfs.iter().map(|(_, u)| (*u).to_string()).collect();
    cands.push(slp_to_deva(&verb_slp));
    if verify_mantra_sandhi(&cands, &orig_deva, None, true).0 {
        Some(cands)
    } else {
        None
    }
}

fn is_vedic_prefixed_tinanta_fallback(slp_w: &str, lex: &mut UnifiedVedicLexicon) -> Option<Vec<String>> {
    if slp_w.len() < 4 || !VEDIC_FINITE_ENDINGS_SLP.iter().any(|e| slp_w.ends_with(e)) {
        return None;
    }
    if [
        "aH", "am", "ena", "eRa", "Aya", "asya", "ezu", "AnAm", "ARAm", "mARaH", "mARam", "mAnaH",
        "mAnam",
    ]
    .iter()
    .any(|e| slp_w.ends_with(e))
    {
        return None;
    }
    if (slp_w.ends_with("syan") || slp_w.ends_with("zyan"))
        && lex
            .analyze_morph(&slp_to_deva(slp_w))
            .krt_entries
            .iter()
            .any(|k| k.krt == "Satf~" || k.krt == "satr")
    {
        return None;
    }
    let extra_verbs = [
        "sfjate", "sfjante", "stfRAti", "stfRanti", "Sete", "Serate", "yanti", "eti", "emi",
        "iyAt", "ayAni", "Aha", "AhuH", "uvAca", "UcuH", "mantrayAmahE", "yajAmahE", "IDe", "iDe",
        "eDe", "Ihe", "Ize", "Iqe", "Uce", "Aste", "Asate",
    ];
    for pf in [
        "prati", "pari", "aBi", "aDi", "anu", "apa", "ava", "ati", "api", "upa", "parA", "sam",
        "pra", "niH", "duH", "ut", "vi", "ni", "A",
    ] {
        let Some(rem) = peel_one_upasarga_slp_best(slp_w, pf, true, lex, false) else {
            continue;
        };
        if rem.len() < 3 {
            continue;
        }
        let rem_deva = slp_to_deva(&rem);
        let rem_m = lex.analyze_morph(&rem_deva);
        let is_simplex_tin = rem_m.tin_entries.iter().any(|t| t.prefixes.is_empty());
        let is_vedic_let = ["An", "At", "Ati", "As"].iter().any(|e| rem.ends_with(e))
            && rem.len() >= 4
            && lex
                .analyze_morph(&slp_to_deva(&format!("{}ati", &rem[..rem.len() - 2])))
                .tin_entries
                .iter()
                .any(|t| t.prefixes.is_empty());
        if is_simplex_tin || is_vedic_let || extra_verbs.contains(&rem.as_str()) {
            let upa_deva = upasarga_slp_to_deva(pf).unwrap();
            let cands = vec![upa_deva.to_string(), rem_deva];
            if verify_mantra_sandhi(&cands, &slp_to_deva(slp_w), None, true).0 {
                return Some(cands);
            }
        }
    }
    None
}

pub fn strip_leading_upasargas_tinanta(slp_w: &str, lex: &mut UnifiedVedicLexicon) -> Option<Vec<String>> {
    if let Some(cached) = lex.prefixed_tin_cache.get(slp_w) {
        return cached.clone();
    }
    let res = strip_leading_upasargas_tinanta_uncached(slp_w, lex);
    lex.prefixed_tin_cache.insert(slp_w.to_string(), res.clone());
    res
}

fn strip_leading_upasargas_tinanta_uncached(
    slp_w: &str,
    lex: &mut UnifiedVedicLexicon,
) -> Option<Vec<String>> {
    if pronominal_never_split_slp().contains(slp_w) {
        return None;
    }
    let deva_w = slp_to_deva(slp_w);
    if simplex_tinanta_allowlist().contains(deva_w.as_str()) {
        return None;
    }
    if matches!(
        slp_w,
        "anvemi" | "anveti" | "anvezi" | "anvetu" | "anvemaH" | "anvemuH"
    ) {
        return Some(vec!["अनु".to_string(), slp_to_deva(&slp_w[3..])]);
    }
    if [
        "उत्तरतः", "अन्तरतः", "दक्षिणतः", "पुरतः", "पृष्ठतः", "अभितः", "परितः", "सर्वतः",
        "उभयतः", "अन्यतः", "अग्रतः", "मध्यतः", "पश्चात्", "अधस्तात्", "उपरिष्टात्",
    ]
    .iter()
    .any(|s| deva_w.ends_with(s))
    {
        return None;
    }
    let morph = lex.analyze_morph(&deva_w);
    if morph.is_avyaya {
        return None;
    }
    if !morph.krt_entries.is_empty()
        && !morph.tin_entries.is_empty()
        && morph.tin_entries.iter().all(|t| t.lakara == "lf~N")
    {
        return None;
    }
    if morph.is_subanta
        && !morph.tin_entries.is_empty()
        && morph
            .tin_entries
            .iter()
            .all(|t| (t.purusha == "maDyama" && t.vacana == "dvi") || t.lakara == "lu~w")
    {
        return None;
    }
    let has_kta_or_kta_stem = morph.krt_entries.iter().any(|k| k.krt.contains("kta"))
        || morph
            .sub_stems
            .iter()
            .any(|st| ["ta", "tA", "wa", "wA", "na", "nA"].iter().any(|e| st.ends_with(e)));
    if morph.is_subanta && morph.tin_entries.is_empty() {
        if morph.has_non_krt_subanta
            || has_kta_or_kta_stem
            || ["tAm", "wAm", "tAt", "wAt", "tAH", "taH"]
                .iter()
                .any(|e| slp_w.ends_with(e))
        {
            return None;
        }
        return is_vedic_prefixed_tinanta_fallback(slp_w, lex);
    }
    if !morph.tin_entries.is_empty() {
        if morph.is_subanta
            && has_kta_or_kta_stem
            && ["tAm", "wAm", "tAt", "wAt", "taH", "waH"]
                .iter()
                .any(|e| slp_w.ends_with(e))
            && morph.tin_entries.iter().all(|t| {
                (t.lakara == "lo~w"
                    && (slp_w.ends_with("tAt") || slp_w.ends_with("wAt") || t.vacana == "eka"))
                    || (t.lakara == "la~w" && t.purusha == "praTama" && t.vacana == "dvi")
            })
        {
            return None;
        }
        if morph.tin_entries.iter().any(|t| t.prefixes.is_empty()) {
            return None;
        }
        let mut sorted_tins = morph.tin_entries.clone();
        sorted_tins.sort_by_key(|t| t.prefixes.len());
        for t in sorted_tins {
            if let Some(res) = split_by_prefix_list(slp_w, &t.prefixes, lex, false) {
                return Some(res);
            }
        }
    }
    is_vedic_prefixed_tinanta_fallback(slp_w, lex)
}

pub fn clean_pada_orthography(deva_w: &str) -> String {
    let acc_re = Regex::new(r"[\u{0951}-\u{0957}\u{1cd0}-\u{1cf4}\u{1cf7}-\u{1cff}]").unwrap();
    let mut w = acc_re.replace_all(deva_w, "").trim().to_string();
    let clen = w.chars().count();
    if w.ends_with('ं') && clen >= 2 {
        w.pop();
        w.push_str("म्");
    } else if w.ends_with("द्") && clen >= 3 {
        w.truncate(w.len() - "द्".len());
        w.push_str("त्");
    } else if w.ends_with("ड्") && clen >= 3 {
        w.truncate(w.len() - "ड्".len());
        w.push_str("ट्");
    } else if w.ends_with("ग्") && clen >= 3 {
        w.truncate(w.len() - "ग्".len());
        w.push_str("क्");
    } else if w.ends_with("ब्") && clen >= 3 {
        w.truncate(w.len() - "ब्".len());
        w.push_str("प्");
    }
    w
}

pub fn hyphenate_compound_pada(deva_w: &str, lex: &mut UnifiedVedicLexicon) -> String {
    let clean_w = clean_pada_orthography(deva_w);
    let bare = normalize_lookup_key(&clean_w);
    if clean_w.contains('-') || never_hyphenate_words().contains(bare.as_str()) {
        return clean_w;
    }
    if let Some(ch) = lex.get_canonical_hyphenation(&bare) {
        if ch.contains('-') && is_valid_compound_hyphenation(&ch, &bare) {
            return ch;
        }
    }
    if let Some(by_mks) = lex.form_accents.get(&bare) {
        if by_mks
            .values()
            .any(|srcs| srcs.keys().any(|s| s == "RV" || s == "AV"))
        {
            return clean_w;
        }
    }
    for (_, _, h_opt) in lex.project_stem_accents(&bare) {
        if let Some(h) = h_opt {
            if h.contains('-')
                && is_valid_compound_hyphenation(&h, &bare)
                && verify_mantra_sandhi(&[h.clone()], &clean_w, None, true).0
            {
                return h;
            }
        }
    }
    if !matches!(
        bare.as_str(),
        "आहवनीयम्"
            | "आहवनीयः"
            | "आहवनीये"
            | "आहवनीयात्"
            | "उत्तरेण"
            | "उत्तरतः"
            | "उत्तराम्"
            | "उत्तरम्"
            | "उत्तरः"
    ) && !bare.starts_with("विश्व")
    {
        let morph = lex.analyze_morph(&bare);
        if !pronominal_never_split_slp().contains(morph.slp.as_str()) && !morph.krt_entries.is_empty()
        {
            let mut pref_krt: Vec<_> = morph
                .krt_entries
                .iter()
                .filter(|k| {
                    !k.prefixes.is_empty()
                        && ["ktvA", "tumun", "tumu~n", "kta", "Satf", "SAnac", "cAnaS"]
                            .iter()
                            .any(|t| k.krt.contains(t))
                        && !(morph.has_non_krt_subanta
                            && k.krt.contains("ktvA")
                            && morph.slp.ends_with("sya"))
                })
                .cloned()
                .collect();
            if !pref_krt.is_empty() && !morph.krt_entries.iter().any(|k| k.prefixes.is_empty()) {
                pref_krt.sort_by_key(|k| k.prefixes.len());
                for k in pref_krt {
                    if let Some(parts) = split_by_prefix_list(&morph.slp, &k.prefixes, lex, true) {
                        if parts.len() >= 2 {
                            if parts[0] == "आ" && parts[1].starts_with('आ') {
                                continue;
                            }
                            if parts[0] == "उत्"
                                && parts[1].starts_with("स्त")
                                && !clean_w.contains("स्त")
                            {
                                continue;
                            }
                            let cand = parts.join("-");
                            if is_valid_compound_hyphenation(&cand, &bare)
                                && verify_mantra_sandhi(&[cand.clone()], &clean_w, None, true).0
                            {
                                return cand;
                            }
                        }
                    }
                }
            }
        }
    }
    clean_w
}

fn prevocalic_cons_restorations(seg: &str, next_ch: Option<char>) -> Vec<(String, f64)> {
    let mut out = vec![(seg.to_string(), 0.1)];
    let Some(c) = seg.chars().last() else {
        return out;
    };
    let n = seg.len();
    if c == 'y' && n >= 2 {
        out.push((format!("{}i", &seg[..n - 1]), 0.05));
        out.push((format!("{}I", &seg[..n - 1]), 0.35));
    } else if c == 'v' {
        if seg == "v" {
            let pen = if matches!(next_ch, Some('A' | 'E' | 'a')) { 0.45 } else { 0.0 };
            out.push(("u".to_string(), pen));
        } else {
            out.push((format!("{}u", &seg[..n - 1]), 0.05));
            out.push((format!("{}U", &seg[..n - 1]), 0.35));
            if seg.ends_with("Av") && n >= 3 {
                out.push((format!("{}O", &seg[..n - 2]), 0.05));
            }
            if seg.ends_with("av") && n >= 3 {
                out.push((format!("{}o", &seg[..n - 2]), 0.25));
            }
        }
    } else if c == 'd' && n >= 2 {
        out.push((format!("{}t", &seg[..n - 1]), 0.05));
    } else if c == 'r' && n >= 3 {
        let prev = seg[..n - 1].chars().last().unwrap_or('a');
        if !matches!(prev, 'a' | 'A')
            || matches!(
                seg,
                "punar" | "prAtar" | "antar" | "svar" | "ahar" | "uzar" | "mAtar" | "pitar"
                    | "BrAtar" | "Avar"
            )
        {
            out.push((format!("{}H", &seg[..n - 1]), 0.08));
        }
    } else if c == 'g' && n >= 3 {
        out.push((format!("{}k", &seg[..n - 1]), 0.15));
    } else if c == 'q' && n >= 3 {
        out.push((format!("{}w", &seg[..n - 1]), 0.15));
    } else if c == 'L' && n >= 3 {
        out.push((format!("{}w", &seg[..n - 1]), 0.05));
        out.push((format!("{}q", &seg[..n - 1]), 0.05));
    } else if (seg.ends_with("nn") || seg.ends_with("NN")) && n >= 4 {
        out.push((seg[..n - 1].to_string(), 0.05));
    } else if seg.ends_with("Ay") && n >= 4 {
        out.push((format!("{}E", &seg[..n - 2]), 0.2));
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn generate_chunk_transitions(
    slp: &str,
    pos: usize,
    req_prefix: &str,
    lex: &mut UnifiedVedicLexicon,
    next_tok_starts_vowel: bool,
    next_tok_starts_voiced: bool,
    next_tok_is_avagraha: bool,
    is_end_of_clause: bool,
    next_tok_starts_nasal: bool,
) -> Vec<(usize, String, String, f64)> {
    let l = slp.len();
    let mut out = Vec::new();
    let mut eval_word = |w_slp: &str, extra_pen: f64, lex: &mut UnifiedVedicLexicon| -> Option<f64> {
        if w_slp.is_empty() || (w_slp.len() == 1 && w_slp != "A" && w_slp != "u") {
            return None;
        }
        let mut sc = lex.word_score_slp(w_slp);
        if sc <= 0 {
            if w_slp.len() >= 5 && VEDIC_FINITE_ENDINGS_SLP.iter().any(|e| w_slp.ends_with(e)) {
                if strip_leading_upasargas_tinanta(w_slp, lex).is_some() {
                    sc = 60;
                } else {
                    return None;
                }
            } else {
                return None;
            }
        }
        if sc >= 900 {
            Some(2.3 + extra_pen)
        } else if sc >= 20 {
            Some(4.0 - ((1.0 + sc as f64).ln() * 0.22).min(1.2) + extra_pen)
        } else {
            Some(5.4 - ((1.0 + sc as f64).ln() * 0.1).min(0.3) + extra_pen)
        }
    };

    let max_end = l.min(pos + 24);
    for end in (pos + 1)..=max_end {
        let seg = format!("{req_prefix}{}", &slp[pos..end]);
        let at_chunk_end = end == l;
        let next_ch = slp[end..].chars().next();

        if at_chunk_end {
            if matches!(
                seg.as_str(),
                "no" | "taTo" | "aTo" | "mo" | "teno" | "pro" | "uto"
            ) && ((next_tok_starts_vowel && !next_tok_is_avagraha)
                || matches!(seg.as_str(), "taTo" | "aTo" | "teno" | "pro" | "uto"))
            {
                let u_left = match seg.as_str() {
                    "no" => "na",
                    "taTo" => "taTA",
                    "aTo" => "aTa",
                    "mo" => "mA",
                    "teno" => "tena",
                    "pro" => "pra",
                    _ => "uta",
                };
                if let Some(c_l) = eval_word(u_left, 0.0, lex) {
                    out.push((end, "u".to_string(), u_left.to_string(), c_l));
                }
            }
            let mut final_cands: Vec<(String, f64)> = Vec::new();
            if seg == "vA" && next_tok_starts_vowel {
                final_cands.push(("vE".to_string(), 0.0));
            } else {
                let mut raw_pen = 0.0;
                if seg.len() >= 2
                    && seg
                        .chars()
                        .last()
                        .is_some_and(|c| "dqgbrSzsM".contains(c))
                {
                    raw_pen = 4.5;
                } else if next_tok_starts_vowel
                    && (seg.ends_with('a') || seg.ends_with('A'))
                    && seg.len() >= 2
                    && (lex.word_score_slp(&format!("{seg}H")) >= 20
                        || (seg.ends_with("smA")
                            && lex.word_score_slp(&format!("{}E", &seg[..seg.len() - 1])) >= 20))
                {
                    raw_pen = 1.5;
                }
                final_cands.push((seg.clone(), raw_pen));
            }
            let sl = seg.len();
            if seg.ends_with('M') && sl >= 2 {
                final_cands.push((format!("{}m", &seg[..sl - 1]), 0.0));
                final_cands.push((format!("{}n", &seg[..sl - 1]), 0.35));
            }
            if seg.ends_with('o') && sl >= 2 {
                if seg == "no" && !(next_tok_is_avagraha || next_tok_starts_voiced) {
                    // no + vowel/voiceless = na + u
                } else if next_tok_is_avagraha || next_tok_starts_voiced {
                    final_cands.push((format!("{}aH", &seg[..sl - 1]), 0.0));
                } else {
                    final_cands.push((format!("{}aH", &seg[..sl - 1]), 0.7));
                }
            }
            if seg.ends_with('r') && sl >= 3 {
                final_cands.push((format!("{}H", &seg[..sl - 1]), 0.0));
            }
            if sl >= 2 && matches!(seg.chars().last(), Some('S' | 'z' | 's')) && !is_end_of_clause {
                final_cands.push((format!("{}H", &seg[..sl - 1]), 0.0));
            }
            if seg.ends_with('d') && sl >= 2 {
                final_cands.push((format!("{}t", &seg[..sl - 1]), 0.0));
            }
            if sl >= 2 && matches!(seg.chars().last(), Some('c' | 'j' | 'l')) && !is_end_of_clause {
                final_cands.push((format!("{}t", &seg[..sl - 1]), 0.25));
            }
            if seg.ends_with('n') && sl >= 2 && next_tok_starts_nasal {
                final_cands.push((format!("{}t", &seg[..sl - 1]), 0.25));
            }
            if (seg.ends_with("nn") || seg.ends_with("NN")) && sl >= 4 && next_tok_starts_vowel {
                final_cands.push((seg[..sl - 1].to_string(), 0.0));
            }
            if seg.ends_with('y') && next_tok_starts_vowel {
                if sl >= 2 {
                    final_cands.push((format!("{}i", &seg[..sl - 1]), 0.05));
                    final_cands.push((format!("{}I", &seg[..sl - 1]), 0.35));
                }
                if seg == "Dy" {
                    final_cands.push(("hi".to_string(), 0.05));
                }
            }
            if seg.ends_with('v') && next_tok_starts_vowel {
                if seg == "v" {
                    final_cands.push(("u".to_string(), 0.0));
                } else if sl >= 2 {
                    final_cands.push((format!("{}u", &seg[..sl - 1]), 0.05));
                    final_cands.push((format!("{}U", &seg[..sl - 1]), 0.35));
                }
                if seg.ends_with("Av") && sl >= 3 {
                    final_cands.push((format!("{}O", &seg[..sl - 2]), 0.05));
                }
            }
            if seg == "sa" && !is_end_of_clause {
                final_cands.push(("saH".to_string(), 0.0));
            }
            if seg == "eza" && !is_end_of_clause {
                final_cands.push(("ezaH".to_string(), 0.0));
            }
            if seg.ends_with('A') && sl >= 2 && (next_tok_starts_vowel || next_tok_starts_voiced) {
                if next_tok_starts_vowel && (seg.ends_with("smA") || seg.ends_with("AmahA")) {
                    final_cands.push((format!("{}E", &seg[..sl - 1]), 0.0));
                }
                if next_tok_starts_vowel {
                    final_cands.push((format!("{seg}H"), 0.0));
                } else {
                    let seg_m = lex.analyze_morph(&slp_to_deva(&seg));
                    let pen = if matches!(
                        seg.as_str(),
                        "sA" | "ezA" | "yA" | "vA" | "mA" | "taTA" | "yaTA" | "yadA" | "tadA"
                            | "BUtvA" | "hotA" | "yozA" | "vfzA" | "brahmA" | "anuzWyA"
                    ) || seg.ends_with("tvA")
                        || seg.ends_with("yA")
                        || seg_m.is_stri_prathama_eka
                        || seg_m.is_avyaya
                    {
                        0.55
                    } else {
                        0.05
                    };
                    final_cands.push((format!("{seg}H"), pen));
                }
            }
            if seg.ends_with('a') && sl >= 2 && next_tok_starts_vowel {
                final_cands.push((format!("{seg}H"), 0.0));
                final_cands.push((format!("{}e", &seg[..sl - 1]), 0.25));
            }
            if (seg.ends_with("Ms") || seg.ends_with("MS") || seg.ends_with("Mz")) && sl >= 4 {
                final_cands.push((format!("{}n", &seg[..sl - 2]), 0.05));
            }
            if seg.ends_with("nts") && sl >= 5 {
                final_cands.push((seg[..sl - 2].to_string(), 0.05));
            }
            if seg.ends_with("nt") && sl >= 4 {
                final_cands.push((seg[..sl - 1].to_string(), 0.05));
            }
            if seg.ends_with('q') && sl >= 3 {
                final_cands.push((format!("{}w", &seg[..sl - 1]), 0.0));
            }
            if seg.ends_with('g') && sl >= 3 {
                final_cands.push((format!("{}k", &seg[..sl - 1]), 0.0));
            }
            if seg.ends_with('b') && sl >= 3 {
                final_cands.push((format!("{}p", &seg[..sl - 1]), 0.0));
            }
            if seg.ends_with('N') && sl >= 3 && next_tok_starts_nasal {
                final_cands.push((format!("{}k", &seg[..sl - 1]), 0.0));
            }
            if seg.ends_with('Y') && sl >= 3 {
                final_cands.push((format!("{}n", &seg[..sl - 1]), 0.0));
            }

            let mut seen_w = HashSet::new();
            for (w_c, pen) in final_cands {
                if !seen_w.insert(w_c.clone()) {
                    continue;
                }
                if let Some(cost) = eval_word(&w_c, pen, lex) {
                    out.push((end, String::new(), w_c, cost));
                }
            }
            continue;
        }

        let nch = next_ch.unwrap();
        let sl = seg.len();
        if !is_slp_vowel(nch) {
            let raw_in_pen = if sl >= 2 && matches!(seg.chars().last(), Some('d' | 'q' | 'g' | 'b')) {
                2.0
            } else {
                0.1
            };
            if let Some(cost) = eval_word(&seg, raw_in_pen, lex) {
                out.push((end, String::new(), seg.clone(), cost));
            }
            if seg.ends_with('N') && sl >= 3 {
                if matches!(nch, 'n' | 'm') {
                    let w = format!("{}k", &seg[..sl - 1]);
                    if let Some(c) = eval_word(&w, 0.05, lex) {
                        out.push((end, String::new(), w, c));
                    }
                } else if "kKgG".contains(nch) {
                    let w = format!("{}m", &seg[..sl - 1]);
                    if let Some(c) = eval_word(&w, 0.15, lex) {
                        out.push((end, String::new(), w, c));
                    }
                }
            }
            if seg.ends_with('Y') && sl >= 2 && "cCjJSC".contains(nch) {
                if seg.ends_with("AY")
                    && (slp[end..].starts_with("cakr")
                        || slp[end..].starts_with("cakAr")
                        || slp[end..].starts_with("cakf"))
                {
                    out.push((end, String::new(), format!("{}m", &seg[..sl - 1]), 1.8));
                }
                let wn = format!("{}n", &seg[..sl - 1]);
                if let Some(cn) = eval_word(&wn, 0.12, lex) {
                    out.push((end, String::new(), wn.clone(), cn));
                    if nch == 'C' {
                        out.push((end + 1, "S".to_string(), wn, cn + 0.05));
                    }
                }
                let wm = format!("{}m", &seg[..sl - 1]);
                if let Some(cm) = eval_word(&wm, 0.15, lex) {
                    out.push((end, String::new(), wm, cm));
                }
            }
            if sl >= 2 && matches!(seg.chars().last(), Some('M' | 'R' | 'n' | 'm')) {
                let wm = format!("{}m", &seg[..sl - 1]);
                if let Some(cm) = eval_word(&wm, 0.15, lex) {
                    out.push((end, String::new(), wm, cm));
                }
                if seg.ends_with('M') || seg.ends_with('n') {
                    let wn = format!("{}n", &seg[..sl - 1]);
                    if let Some(cn) = eval_word(&wn, 0.3, lex) {
                        out.push((end, String::new(), wn, cn));
                    }
                }
            }
            if seg.ends_with('g') && sl >= 3 {
                let w = format!("{}k", &seg[..sl - 1]);
                if let Some(c) = eval_word(&w, 0.08, lex) {
                    out.push((end, String::new(), w, c));
                }
            }
            if seg.ends_with('q') && sl >= 3 {
                let w = format!("{}w", &seg[..sl - 1]);
                if let Some(c) = eval_word(&w, 0.08, lex) {
                    out.push((end, String::new(), w, c));
                }
            }
            if seg.ends_with('b') && sl >= 3 {
                let w = format!("{}p", &seg[..sl - 1]);
                if let Some(c) = eval_word(&w, 0.08, lex) {
                    out.push((end, String::new(), w, c));
                }
            }
            if (seg.ends_with("Ms") || seg.ends_with("MS") || seg.ends_with("Mz")) && sl >= 4 {
                let w = format!("{}n", &seg[..sl - 2]);
                if let Some(c) = eval_word(&w, 0.15, lex) {
                    out.push((end, String::new(), w, c));
                }
            }
            if (seg.ends_with("nt") || seg.ends_with("wt")) && sl >= 3 && nch == 's' {
                let w = seg[..sl - 1].to_string();
                if let Some(c) = eval_word(&w, 0.1, lex) {
                    out.push((end, String::new(), w, c));
                }
            }
            if sl >= 2
                && (matches!(seg.chars().last(), Some('d' | 'c' | 'j' | 'l'))
                    || (seg.ends_with('n') && matches!(nch, 'n' | 'm')))
            {
                let wt = format!("{}t", &seg[..sl - 1]);
                if let Some(ct) = eval_word(&wt, 0.12, lex) {
                    out.push((end, String::new(), wt.clone(), ct));
                    if seg.ends_with('c') && nch == 'C' {
                        out.push((end + 1, "S".to_string(), wt.clone(), ct + 0.05));
                    }
                    if seg.ends_with('d') && nch == 'D' {
                        out.push((end + 1, "h".to_string(), wt, ct + 0.05));
                    }
                }
            }
            if seg.ends_with("ar") && sl >= 3 {
                for lv in ['a', 'A'] {
                    let w_c = format!("{}{lv}", &seg[..sl - 2]);
                    if let Some(cr) = eval_word(&w_c, 0.25, lex) {
                        out.push((end, "f".to_string(), w_c, cr));
                    }
                }
            }
            if nch == 'C' && matches!(seg.as_str(), "ta" | "ya" | "eta") {
                let wt = format!("{seg}t");
                if let Some(ct) = eval_word(&wt, 0.2, lex) {
                    out.push((end + 1, "S".to_string(), wt, ct));
                }
            }
            if seg.ends_with('o') && sl >= 2 && "gGNjJYqQRdDnbBmyrlvh".contains(nch) {
                let w = format!("{}aH", &seg[..sl - 1]);
                if let Some(cv) = eval_word(&w, 0.12, lex) {
                    out.push((end, String::new(), w, cv));
                }
            }
            if sl >= 2 && matches!(seg.chars().last(), Some('r' | 'S' | 'z' | 's')) {
                let w = format!("{}H", &seg[..sl - 1]);
                if let Some(cv) = eval_word(&w, 0.12, lex) {
                    out.push((end, String::new(), w, cv));
                }
            }
            if seg.ends_with('A') && sl >= 3 && "gGNjJYqQRdDnbBmyrlvh".contains(nch) {
                let w = format!("{seg}H");
                if let Some(cv) = eval_word(&w, 0.35, lex) {
                    out.push((end, String::new(), w, cv));
                }
            }
            if matches!(seg.as_str(), "sa" | "eza") {
                let w = format!("{seg}H");
                if let Some(cv) = eval_word(&w, 0.12, lex) {
                    out.push((end, String::new(), w, cv));
                }
            }
        } else {
            if !seg.chars().last().is_some_and(is_slp_vowel) {
                if seg == "yady" && nch == 'u' {
                    out.push((end, String::new(), "yadi".to_string(), 2.2));
                } else if seg == "svar" {
                    out.push((end, String::new(), "svaH".to_string(), 2.4));
                }
                for (w_c, pen) in prevocalic_cons_restorations(&seg, Some(nch)) {
                    if let Some(c) = eval_word(&w_c, pen, lex) {
                        out.push((end, String::new(), w_c, c));
                    }
                }
            }
            if seg == "vA" {
                if let Some(c) = eval_word("vE", 0.05, lex) {
                    out.push((end, String::new(), "vE".to_string(), c));
                }
            } else if matches!(seg.chars().last(), Some('I' | 'U' | 'e' | 'o')) {
                if let Some(c) = eval_word(&seg, 0.25, lex) {
                    out.push((end, String::new(), seg.clone(), c));
                }
            }
        }

        let last_ch = slp[..end].chars().last().unwrap();
        if let Some(pairs) = inv_vowel_sandhi(last_ch) {
            if sl >= 2 {
                let base_pre = &seg[..sl - 1];
                for (idx_vs, &(lv, rv)) in pairs.iter().enumerate() {
                    let w_c = format!("{base_pre}{lv}");
                    if w_c.len() == 1 && w_c != "A" && w_c != "u" {
                        continue;
                    }
                    let mut v_pen = 0.25 + (idx_vs as f64) * 0.005;
                    if lv == "a"
                        && !super::sb_function_words_slp().contains(w_c.as_str())
                        && w_c.len() >= 4
                    {
                        let wm = lex.analyze_morph(&slp_to_deva(&w_c));
                        if wm.voc_possible && !wm.has_non_voc_subanta && !wm.is_avyaya && !wm.is_tinanta
                        {
                            v_pen += 2.0;
                        }
                    }
                    if let Some(c) = eval_word(&w_c, v_pen, lex) {
                        out.push((end, rv.to_string(), w_c, c));
                    }
                }
            }
        }

        if matches!(nch, '\'' | 'Z') && matches!(last_ch, 'e' | 'o') {
            if last_ch == 'o' {
                let w_v = format!("{}aH", &seg[..sl - 1]);
                if let Some(cv) = eval_word(&w_v, 0.05, lex) {
                    out.push((end + 1, "a".to_string(), w_v, cv));
                }
            }
            if let Some(ce) = eval_word(&seg, 0.05, lex) {
                out.push((end + 1, "a".to_string(), seg, ce));
            }
        }
    }
    out
}

pub fn split_chunk_to_padas_dp(
    chunk_deva: &str,
    lex: &mut UnifiedVedicLexicon,
    next_tok_deva: &str,
    is_end_of_clause: bool,
    leading_avagraha_in: bool,
) -> Vec<String> {
    let raw = chunk_deva.trim();
    if raw.is_empty() || !deva_re().is_match(raw) {
        return Vec::new();
    }
    if raw.contains('-') && !raw.contains('ऽ') {
        let parts: Vec<&str> = raw.split('-').filter(|p| !p.is_empty()).collect();
        if parts.len() >= 2 && parts.iter().all(|p| deva_re().is_match(p)) {
            let whole_slp = deva_to_slp(&raw.replace('-', ""));
            let restored_last = split_chunk_to_padas_dp(
                parts.last().unwrap(),
                lex,
                next_tok_deva,
                is_end_of_clause,
                false,
            );
            if restored_last.len() == 1 {
                let mut cand_parts: Vec<String> = parts[..parts.len() - 1]
                    .iter()
                    .map(|s| (*s).to_string())
                    .collect();
                cand_parts.push(restored_last[0].clone());
                let cand = cand_parts.join("-");
                if strip_leading_upasargas_tinanta(&whole_slp, lex).is_none() {
                    return vec![cand];
                }
            }
        }
    }

    let mut leading_avagraha = leading_avagraha_in;
    let mut clean_d = sanscript::accent::strip_accents(raw).replace('-', "");
    if clean_d == "ॐ" {
        return vec!["ओम्".to_string()];
    }
    if clean_d.starts_with('ऽ') {
        leading_avagraha = true;
        clean_d = clean_d.trim_start_matches('ऽ').to_string();
    }
    let slp_raw = deva_to_slp(&clean_d.replace('ॐ', "ओम्"));
    let slp = Regex::new(r"[^a-zA-Z']").unwrap().replace_all(&slp_raw, "").into_owned();
    if slp.is_empty() {
        return Vec::new();
    }

    let next_slp = if !next_tok_deva.is_empty() {
        let nt = sanscript::accent::strip_accents(next_tok_deva).replace('-', "");
        deva_to_slp(&nt)
    } else {
        String::new()
    };
    let next_is_av = next_tok_deva.starts_with('ऽ');
    let next_c0 = next_slp.chars().next();
    let next_starts_v = next_c0.is_some_and(is_slp_vowel);
    let next_starts_voiced = next_c0.is_some_and(|c| "gGNjJYqQRdDnbBmyrlvh".contains(c));
    let next_starts_nasal = next_c0.is_some_and(|c| "nmNR".contains(c));

    let init_prefix = if leading_avagraha { "a".to_string() } else { String::new() };
    let l = slp.len();
    type State = (usize, String);
    let mut dp: HashMap<State, (f64, Option<State>, String)> = HashMap::new();
    let start_st = (0usize, init_prefix);
    dp.insert(start_st.clone(), (0.0, None, String::new()));
    let mut by_pos: Vec<Vec<State>> = vec![Vec::new(); l + 1];
    by_pos[0].push(start_st);

    for pos in 0..l {
        let mut states = std::mem::take(&mut by_pos[pos]);
        states.sort_by(|a, b| {
            let ca = dp[a].0;
            let cb = dp[b].0;
            ca.total_cmp(&cb).then_with(|| a.cmp(b))
        });
        states.dedup();
        states.truncate(8);
        for st in states {
            let cur_cost = dp[&st].0;
            let req_pf = st.1.clone();
            let trans = generate_chunk_transitions(
                &slp,
                pos,
                &req_pf,
                lex,
                next_starts_v,
                next_starts_voiced,
                next_is_av,
                is_end_of_clause,
                next_starts_nasal,
            );
            for (nxt_pos, nxt_pf, w_slp, t_cost) in trans {
                let nc = cur_cost + t_cost;
                let nxt_st = (nxt_pos, nxt_pf);
                let replace = dp.get(&nxt_st).is_none_or(|(old_c, _, _)| nc < *old_c);
                if replace {
                    if !dp.contains_key(&nxt_st) {
                        by_pos[nxt_pos].push(nxt_st.clone());
                    }
                    dp.insert(nxt_st, (nc, Some(st.clone()), w_slp));
                }
            }
        }
    }

    if let Some((uc, _, _)) = dp.get(&(l, "u".to_string())).cloned() {
        let u_cost = uc + 2.0;
        let goal_st = (l, String::new());
        if dp.get(&goal_st).is_none_or(|(oc, _, _)| u_cost < *oc) {
            dp.insert(goal_st, (u_cost, Some((l, "u".to_string())), "u".to_string()));
        }
    }

    let goal = (l, String::new());
    if !dp.contains_key(&goal) {
        let fb = if leading_avagraha {
            format!("अ{clean_d}")
        } else {
            clean_d
        };
        return vec![clean_pada_orthography(&fb)];
    }

    let mut words_slp = Vec::new();
    let mut cur = Some(goal);
    while let Some(st) = cur {
        let entry = &dp[&st];
        if entry.1.is_none() {
            break;
        }
        words_slp.push(entry.2.clone());
        cur = entry.1.clone();
    }
    words_slp.reverse();

    let mut final_padas = Vec::new();
    for w_slp in words_slp {
        if let Some(split_tin) = strip_leading_upasargas_tinanta(&w_slp, lex) {
            final_padas.extend(split_tin);
        } else {
            let w_deva = slp_to_deva(&w_slp);
            final_padas.push(hyphenate_compound_pada(&w_deva, lex));
        }
    }
    final_padas
}

pub fn split_vp_with_diagnostics(
    vp_clean: &str,
    lex: &mut UnifiedVedicLexicon,
) -> (Vec<String>, Vec<usize>, HashSet<usize>, Vec<String>) {
    let t1 = Regex::new(r"(?s)\+\+\+.*?\+\+\+").unwrap().replace_all(vp_clean, " ");
    let t2 = Regex::new(r"\[\[([^|\]]+)\|([^\]]+)\]\]").unwrap().replace_all(&t1, "$2");
    let t3 = Regex::new(r"[\u{0951}-\u{0957}\u{1cd0}-\u{1cf4}\u{1cf7}-\u{1cff}]").unwrap().replace_all(&t2, "");
    let t4 = FRegex::new(r"(?<=[\u{0900}-\u{097f}])-(?=\s|$)").unwrap().replace_all(&t3, " —");
    let txt = FRegex::new(r"(?:^|(?<=\s))-(?=[\u{0900}-\u{097f}])").unwrap().replace_all(&t4, "— ").into_owned();

    let tok_re = Regex::new(r#"[।॥,;:—–"“”]+|[\u{0900}-\u{0963}\u{0971}-\u{097f}\-ऽ]+"#).unwrap();
    let tokens: Vec<String> = tok_re.find_iter(&txt).map(|m| m.as_str().to_string()).collect();
    let n = tokens.len();

    let mut padas = Vec::new();
    let mut clause_ids = Vec::new();
    let mut minor_breaks = HashSet::new();
    let mut morph_ambigs = Vec::new();
    let mut cur_clause = 0usize;
    let mut pending_minor = false;

    for (i, raw_tok) in tokens.iter().enumerate() {
        if !deva_re().is_match(raw_tok) {
            if raw_tok.contains(['।', '॥', '"', '“', '”']) {
                cur_clause += 1;
                pending_minor = false;
            } else if raw_tok.contains([',', ';', '—', '–']) {
                pending_minor = true;
            }
            continue;
        }
        let tok = raw_tok.trim_matches('-');
        if tok.is_empty() || !deva_re().is_match(tok) {
            continue;
        }
        let mut nxt_tok = String::new();
        let mut end_clause = true;
        for tj in &tokens[i + 1..] {
            if tj.contains(['।', '॥']) {
                end_clause = true;
                break;
            }
            if deva_re().is_match(tj) {
                nxt_tok = tj.trim_matches('-').to_string();
                end_clause = false;
                break;
            }
        }
        let chunk_padas = split_chunk_to_padas_dp(tok, lex, &nxt_tok, end_clause, false);
        if pending_minor && !chunk_padas.is_empty() {
            minor_breaks.insert(padas.len());
            pending_minor = false;
        }

        if !chunk_padas.is_empty() && !nxt_tok.is_empty() && !end_clause {
            let tok_slp = deva_to_slp(tok.replace('-', "").trim_start_matches('ऽ'));
            let nxt_slp = deva_to_slp(&nxt_tok.replace('-', ""));
            let nxt_c0 = nxt_slp.chars().next();
            let nxt_v = nxt_c0.is_some_and(is_slp_vowel);
            let nxt_voiced = nxt_c0.is_some_and(|c| "gGNjJYqQRdDnbBmyrlvh".contains(c));
            let last_pd = chunk_padas.last().unwrap().clone();
            let last_slp = deva_to_slp(&normalize_lookup_key(&last_pd));
            let p_idx = padas.len() + chunk_padas.len() - 1;
            if tok_slp.ends_with('A')
                && nxt_voiced
                && tok_slp.len() >= 2
                && (last_slp.ends_with('A') || last_slp.ends_with("AH"))
            {
                let base_a = last_slp.strip_suffix("AH").unwrap_or(&last_slp);
                if !matches!(
                    base_a,
                    "sA" | "ezA" | "vA" | "mA" | "taTA" | "yaTA" | "yadA" | "tadA" | "BUtvA"
                        | "hotA" | "yozA" | "vfzA" | "brahmA" | "devA" | "lokA" | "gfhA" | "ApA"
                        | "meDyA" | "sarvA" | "etA" | "tA" | "imA" | "anuzWyA"
                ) && !["tvA", "inA", "unA", "eRA", "enA"]
                    .iter()
                    .any(|e| base_a.ends_with(e))
                {
                    let m_sg = lex.analyze_morph(&slp_to_deva(base_a));
                    let m_pl = lex.analyze_morph(&slp_to_deva(&format!("{base_a}H")));
                    if (m_sg.is_stri_prathama_eka || base_a == "yA") && m_pl.has_non_voc_subanta {
                        morph_ambigs.push(format!("morph_aa_aah@{p_idx}:{last_pd}"));
                    }
                }
            } else if tok_slp.ends_with('a')
                && nxt_v
                && tok_slp.len() >= 3
                && (last_slp.ends_with("aH") || last_slp.ends_with('e'))
            {
                let base_a = last_slp
                    .strip_suffix("aH")
                    .or_else(|| last_slp.strip_suffix('e'))
                    .unwrap_or(&last_slp);
                let stem_a = format!("{base_a}a");
                if !matches!(
                    stem_a.as_str(),
                    "apa" | "sa" | "eza" | "ca" | "na" | "aTa" | "eva" | "iva" | "tata" | "ata"
                        | "yata" | "ita" | "kuta" | "aBita" | "parita" | "sarvata"
                ) && !(stem_a.ends_with("Bya") || stem_a.ends_with("ata"))
                {
                    let m_vis = lex.analyze_morph(&slp_to_deva(&format!("{base_a}aH")));
                    let m_e = lex.analyze_morph(&slp_to_deva(&format!("{base_a}e")));
                    if (m_vis.has_non_voc_subanta || m_vis.is_tinanta)
                        && (m_e.has_non_voc_subanta || m_e.is_tinanta)
                    {
                        morph_ambigs.push(format!("morph_ah_e@{p_idx}:{last_pd}"));
                    }
                }
            }
        }
        let _ = n;
        for pd in chunk_padas {
            let is_iti = normalize_lookup_key(&pd) == "इति";
            padas.push(pd);
            clause_ids.push(cur_clause);
            if is_iti {
                cur_clause += 1;
            }
        }
    }

    for idx in 0..padas.len().saturating_sub(1) {
        if clause_ids[idx] != clause_ids[idx + 1] {
            continue;
        }
        let cur_p = padas[idx].clone();
        let nxt_p = padas[idx + 1].clone();
        if cur_p.is_empty() || nxt_p.is_empty() || !nxt_p.chars().next().is_some_and(super::is_deva_vowel) {
            continue;
        }
        let cur_bare = cur_p.replace('-', "");
        if cur_bare.is_empty()
            || matches!(
                cur_bare.as_str(),
                "प्र" | "आ" | "अव" | "अप" | "उप" | "परा" | "अथ" | "च" | "न" | "एव" | "इव"
                    | "वा" | "तथा" | "यथा" | "उत"
            )
            || lex.analyze_morph(&cur_bare).is_avyaya
        {
            continue;
        }
        let last_ch_d = cur_bare.chars().last().unwrap();
        let cands_r: Vec<String> = if last_ch_d == 'ा' {
            vec![
                format!("{cur_p}ः"),
                format!("{}ै", &cur_p[..cur_p.len() - 'ा'.len_utf8()]),
            ]
        } else if ('\u{0915}'..='\u{0939}').contains(&last_ch_d) {
            vec![format!("{cur_p}ः"), format!("{cur_p}े")]
        } else {
            Vec::new()
        };
        if cands_r.is_empty() {
            continue;
        }
        let mut best_r = cands_r[0].clone();
        let mut best_score = (-1i64, -1i64, -1i64);
        for cand in cands_r {
            let c_bare = cand.replace('-', "");
            let c_slp = deva_to_slp(&c_bare);
            let w_sc = lex.word_score_slp(&c_slp);
            let m_c = lex.analyze_morph(&c_bare);
            let m_ok = i64::from(m_c.has_non_voc_subanta || m_c.is_tinanta || m_c.is_avyaya);
            let vis_pref = i64::from(cand.ends_with('ः'));
            let tier = i64::from(w_sc > 0);
            let sc_tup = (tier, w_sc, m_ok * 2 + vis_pref);
            if sc_tup > best_score {
                best_score = sc_tup;
                best_r = cand;
            }
        }
        if best_r != cur_p
            && verify_mantra_sandhi(&[best_r.clone(), nxt_p.clone()], &format!("{cur_p} {nxt_p}"), None, true).0
        {
            let tail2: String = cur_bare
                .chars()
                .rev()
                .take(2)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            let pat = format!(
                "{}\\s+{}",
                regex::escape(&tail2),
                regex::escape(&nxt_p.chars().next().unwrap().to_string())
            );
            if Regex::new(&pat).unwrap().is_match(vp_clean) {
                padas[idx] = best_r;
            }
        }
    }

    (padas, clause_ids, minor_breaks, morph_ambigs)
}

pub fn split_vp_to_padas_with_clauses(
    vp_clean: &str,
    lex: &mut UnifiedVedicLexicon,
) -> (Vec<String>, Vec<usize>) {
    let (padas, clause_ids, _, _) = split_vp_with_diagnostics(vp_clean, lex);
    (padas, clause_ids)
}

pub fn split_vp_to_padas(vp_clean: &str, lex: &mut UnifiedVedicLexicon) -> Vec<String> {
    split_vp_to_padas_with_clauses(vp_clean, lex).0
}
