//! Candidate generator & Pāṇinian accent rules for `shatapatha_solver`.

use regex::Regex;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::OnceLock;

use super::{
    always_anudatta_enclitics, ambiguous_enclitic_accent, anvadesha_2432, anvadesha_2434,
    correlative_stops, deva_to_slp, fast_apply_us_marks, fast_syllable_count,
    fast_syllables_with_marks, hi_8134_triggers, is_upasarga_deva, nipata_8130_triggers,
    normalize_lookup_key, pronominal_never_split_slp, upasarga_accent_marks, upasarga_slp_to_deva,
    yad_vrtta_triggers, MorphInfo, PadaCandidate, UnifiedVedicLexicon, US_SVARITA, US_UDATTA,
};
use crate::sanskrit::accent::reconciler::is_solid_provenance;

#[derive(Clone, Debug, Default)]
pub struct ClauseContext {
    pub is_clause_start: bool,
    pub in_subordinate: bool,
    pub sub_rule: String,
    pub post_8156: bool,
    pub post_8157: bool,
    pub after_initial_voc: bool,
    pub is_amredita: bool,
    pub seen_verb_in_sub: bool,
}

fn corpus_tie_order(s: &str) -> Option<usize> {
    match s {
        "SB-M" => Some(0),
        "VS-M" => Some(1),
        "VS-K" => Some(2),
        "TS" => Some(3),
        "RV" => Some(4),
        "AV" => Some(5),
        "TB" => Some(6),
        "TK" => Some(7),
        "SB-K" => Some(8),
        _ => None,
    }
}

const DICT_ORDER: &[&str] = &["Whitney", "Macdonell", "Lanman", "MW_SB", "MW"];

pub fn aggregate_corpus_counts(srcs: &HashMap<String, i64>) -> Vec<(String, i64)> {
    let mut totals: HashMap<String, i64> = HashMap::new();
    for (s, &f) in srcs {
        if f <= 0 {
            continue;
        }
        if corpus_tie_order(s).is_some() {
            *totals.entry(s.clone()).or_insert(0) += f;
        } else if s == "VS" {
            *totals.entry("VS-M".to_string()).or_insert(0) += f;
        } else if s == "TB_VP" {
            *totals.entry("TB".to_string()).or_insert(0) += f;
        }
    }
    let mut ordered: Vec<(String, i64)> = totals.into_iter().filter(|(_, v)| *v > 0).collect();
    ordered.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| corpus_tie_order(&a.0).unwrap_or(99).cmp(&corpus_tie_order(&b.0).unwrap_or(99)))
    });
    ordered
}

pub fn format_corpus_prov(srcs: &HashMap<String, i64>) -> String {
    let mut tags: Vec<String> = aggregate_corpus_counts(srcs)
        .into_iter()
        .map(|(corp, cnt)| format!("*{corp}*-{cnt}"))
        .collect();
    let mut seen = HashSet::new();
    for &d in DICT_ORDER {
        if srcs.get(d).copied().unwrap_or(0) > 0 {
            let lbl = if d == "MW_SB" {
                "*MW* ŚBr.".to_string()
            } else {
                format!("*{d}*")
            };
            if seen.insert(lbl.clone()) {
                tags.push(lbl);
            }
        }
    }
    tags.join(", ")
}

pub fn lookup_corpus_counts(lex: &UnifiedVedicLexicon, pada_us: &str) -> Vec<(String, i64)> {
    if pada_us.is_empty() || !Regex::new(r"[\u{0905}-\u{0939}\u{0950}]").unwrap().is_match(pada_us) {
        return Vec::new();
    }
    let clean = Regex::new(r"\*+").unwrap().replace_all(pada_us, "").trim().to_string();
    let key = normalize_lookup_key(&clean);
    if key.is_empty() {
        return Vec::new();
    }
    let joined = super::join_virama_vowels(&clean.replace('-', ""));
    let scanned = super::fast_scan_deva_marks_and_glides(&joined);
    if scanned.is_empty() {
        return Vec::new();
    }
    let marks: Vec<String> = scanned
        .into_iter()
        .map(|(m, _)| {
            if m.contains(US_SVARITA) {
                "S".to_string()
            } else if m.contains(US_UDATTA) {
                "U".to_string()
            } else {
                String::new()
            }
        })
        .collect();
    let form_map = lex.lookup_form(&clean);
    let Some(srcs) = form_map.get(&marks) else {
        return Vec::new();
    };
    aggregate_corpus_counts(srcs)
}

pub fn enrich_padapatha_corpus_counts(
    lex: &UnifiedVedicLexicon,
    pada_us: &str,
    just_in: &str,
) -> String {
    let counts = lookup_corpus_counts(lex, pada_us);
    let counts_map: HashMap<&str, i64> = counts.iter().map(|(c, n)| (c.as_str(), *n)).collect();
    if just_in.is_empty() {
        return counts
            .iter()
            .map(|(c, n)| format!("*{c}*-{n}"))
            .collect::<Vec<_>>()
            .join(", ");
    }
    let just = just_in.replace("पा\u{0966}", "पा\u{0970}");
    let tag_no_ref = fancy_regex::Regex::new(
        r"\*(SB-M|SB-K|VS-M|VS-K|VS|TS|RV|AV|TB|TK|TA|EK)\*(?:-\d+)?(?![ \t]+[\d०-९])",
    )
    .unwrap();
    let full_tag_no_ref = fancy_regex::Regex::new(
        r"^\*(SB-M|SB-K|VS-M|VS-K|VS|TS|RV|AV|TB|TK|TA|EK)\*(?:-\d+)?$",
    )
    .unwrap();

    let mut inline_corpora = HashSet::new();
    for part in just.split(';') {
        for seg in part.split(',') {
            let s = seg.trim();
            if !s.is_empty() && !full_tag_no_ref.is_match(s).unwrap_or(false) {
                for caps in tag_no_ref.captures_iter(s).flatten() {
                    let g1 = &caps[1];
                    let cname = if g1 == "VS" && counts_map.contains_key("VS-M") {
                        "VS-M"
                    } else {
                        g1
                    };
                    if counts_map.contains_key(cname) {
                        inline_corpora.insert(cname.to_string());
                    }
                }
            }
        }
    }
    let formatted_corpora: String = counts
        .iter()
        .filter(|(c, _)| !inline_corpora.contains(c.as_str()))
        .map(|(c, n)| format!("*{c}*-{n}"))
        .collect::<Vec<_>>()
        .join(", ");

    let mut new_semi_parts: Vec<String> = Vec::new();
    let mut inserted = false;
    for part in just.split(';') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        let mut kept = Vec::new();
        let mut had_plain_corpus = false;
        for raw_seg in p.split(',') {
            let mut seg = raw_seg.trim().to_string();
            if seg.is_empty() {
                continue;
            }
            if seg.contains("*TA*") || seg.contains("*EK*") {
                had_plain_corpus = true;
                continue;
            }
            if full_tag_no_ref.is_match(&seg).unwrap_or(false) {
                had_plain_corpus = true;
                continue;
            }
            if tag_no_ref.is_match(&seg).unwrap_or(false) {
                seg = tag_no_ref
                    .replace_all(&seg, |caps: &fancy_regex::Captures| {
                        let g1 = &caps[1];
                        let cname = if g1 == "VS" && counts_map.contains_key("VS-M") {
                            "VS-M"
                        } else {
                            g1
                        };
                        if let Some(&cnt) = counts_map.get(cname) {
                            format!("*{cname}*-{cnt}")
                        } else {
                            caps[0].to_string()
                        }
                    })
                    .into_owned();
            }
            kept.push(seg);
        }
        if had_plain_corpus && !inserted {
            if !formatted_corpora.is_empty() {
                kept.push(formatted_corpora.clone());
            }
            inserted = true;
        }
        if !kept.is_empty() {
            new_semi_parts.push(kept.join(", "));
        }
    }
    if !inserted && !formatted_corpora.is_empty() {
        if let Some(first) = new_semi_parts.first_mut() {
            *first = format!("{first}, {formatted_corpora}");
        } else {
            new_semi_parts.push(formatted_corpora);
        }
    }
    if new_semi_parts.is_empty() {
        just
    } else {
        new_semi_parts.join("; ")
    }
}

pub fn stem_final_syl_idx(bare_deva: &str, n_syl: usize) -> usize {
    let slp = deva_to_slp(bare_deva);
    if [
        "asya", "ena", "eRa", "Aya", "AnAm", "ARAm", "ezu", "Asu", "eByaH", "AByaH", "ABiH",
        "AByAm", "ayoH", "Ani", "ARi", "ayA",
    ]
    .iter()
    .any(|e| slp.ends_with(e))
        && n_syl >= 2
    {
        n_syl - 2
    } else {
        n_syl.saturating_sub(1)
    }
}

pub fn derive_paninian_tinanta_accent(
    word_deva: &str,
    morph: &MorphInfo,
    sub_rule: &str,
) -> Vec<(Vec<String>, String)> {
    let bare = normalize_lookup_key(word_deva);
    let slp = &morph.slp;
    let n_syl = fast_syllable_count(&bare);
    if n_syl == 0 {
        return Vec::new();
    }
    let mut out: BTreeMap<Vec<String>, String> = BTreeMap::new();
    let mut ks_opt: Option<Vec<(String, String)>> = None;

    let add = |idx: usize, sutra: &str, out: &mut BTreeMap<Vec<String>, String>| {
        if idx < n_syl {
            let mks: Vec<String> = (0..n_syl)
                .map(|i| if i == idx { "U".to_string() } else { String::new() })
                .collect();
            let prov = if sutra.is_empty() {
                sub_rule.to_string()
            } else {
                format!("{sub_rule}, {sutra}")
            };
            out.entry(mks).or_insert(prov);
        }
    };

    for t in &morph.tin_entries {
        let lak = t.lakara.as_str();
        let gana = t.gana.as_str();
        let prayoga = t.prayoga.as_str();

        if matches!(lak, "la~N" | "lu~N" | "lf~N")
            && bare.starts_with(['अ', 'आ', 'ऐ', 'औ'])
        {
            add(0, "पा॰ ६.४.७१", &mut out);
            continue;
        }
        if matches!(prayoga, "karmani" | "bhave" | "karmaRi" | "BAve")
            && matches!(lak, "la~w" | "lo~w" | "li~N")
        {
            let ks = ks_opt.get_or_insert_with(|| fast_syllables_with_marks(&bare).0);
            for idx in (0..n_syl).rev() {
                if ks[idx].0.contains('य') {
                    add(idx, "यक् पा॰ ३.१.६७, पा॰ ३.१.३", &mut out);
                    break;
                }
            }
            continue;
        }
        if t.sanadi.iter().any(|s| s.contains("nic") || s.contains("Ric"))
            || gana == "Curadi"
            || gana == "curAdi"
        {
            if n_syl >= 3 {
                add(n_syl - 3, "णिच् पा॰ ३.१.३", &mut out);
            }
            if n_syl >= 2
                && ["et", "eyuH", "eta", "eran", "eH", "em", "ema"]
                    .iter()
                    .any(|e| slp.ends_with(e))
            {
                add(n_syl - 2, "णिच् पा॰ ३.१.३", &mut out);
            }
            continue;
        }
        if lak == "lf~w" {
            let ks = ks_opt.get_or_insert_with(|| fast_syllables_with_marks(&bare).0);
            for idx in (0..n_syl).rev() {
                if ks[idx].0.contains('स') || ks[idx].0.contains('य') {
                    add(idx, "स्यतासी पा॰ ३.१.३३, पा॰ ३.१.३", &mut out);
                    break;
                }
            }
            continue;
        }
        if lak == "lu~w" {
            if [
                "tA", "tAsmi", "tAsvaH", "tAsmaH", "tAsi", "tAsTaH", "tAsTa", "tArO", "tAraH",
                "tAhe", "tAse", "tADve",
            ]
            .iter()
            .any(|e| slp.ends_with(e))
            {
                let t_idx = if slp.ends_with("tA") {
                    n_syl - 1
                } else {
                    n_syl.saturating_sub(2)
                };
                let mks: Vec<String> = (0..n_syl)
                    .map(|i| if i == t_idx { "U".to_string() } else { String::new() })
                    .collect();
                out.entry(mks).or_insert_with(|| {
                    "न लुट् पा॰ ८.१.२९, तासि पा॰ ३.१.३, पा॰ ६.१.१८६".to_string()
                });
            }
            continue;
        }
        if lak == "li~N"
            && ["yAt", "yAtAm", "yuH", "yAH", "yAm", "yAma"]
                .iter()
                .any(|e| slp.ends_with(e))
        {
            add(n_syl - 1, "यासुट् परस्मैपदेषूदात्तो ङिच्च पा॰ ३.४.१०३", &mut out);
            continue;
        }
        if matches!(lak, "la~w" | "lo~w" | "li~N") {
            match gana {
                "Bhvadi" | "BvAdi" => add(0, "शप् अनुदात्त पा॰ ३.१.४", &mut out),
                "Tudadi" | "tudAdi" => {
                    if lak == "li~N"
                        && ["et", "eH", "em", "eta", "eyuH", "eran"]
                            .iter()
                            .any(|e| slp.ends_with(e))
                    {
                        let idx = if slp.ends_with("et") || slp.ends_with("eH") || slp.ends_with("em") {
                            n_syl - 1
                        } else {
                            n_syl.saturating_sub(2)
                        };
                        add(idx, "तुदादिभ्यः शः पा॰ ३.१.७७", &mut out);
                    } else {
                        add(n_syl.saturating_sub(2), "तुदादिभ्यः शः पा॰ ३.१.७७", &mut out);
                    }
                }
                "Divadi" | "divAdi" => add(0, "दिवादिभ्यः श्यन् पा॰ ३.१.६९, पा॰ ६.१.१९७", &mut out),
                "Kryadi" | "kryAdi" => {
                    add(n_syl.saturating_sub(2), "क्र्यादिभ्यः श्ना पा॰ ३.१.८१", &mut out);
                    add(n_syl - 1, "क्र्यादिभ्यः श्ना पा॰ ३.१.८१", &mut out);
                }
                "Svadi" | "svAdi" | "Tanadi" | "tanAdi" => {
                    add(n_syl.saturating_sub(2), "स्वादिभ्यः श्नुः पा॰ ३.१.७३, पा॰ ३.१.३", &mut out);
                    add(n_syl - 1, "पा॰ ३.१.३", &mut out);
                }
                "Rudhadi" | "ruDAdi" => {
                    if t.vacana == "eka"
                        && ["ti", "zi", "si", "mi", "tu", "wi", "Di", "hi"]
                            .iter()
                            .any(|e| slp.ends_with(e))
                    {
                        add(n_syl.saturating_sub(2), "रुधादिभ्यः श्नम् पा॰ ३.१.७८, पा॰ ३.१.३", &mut out);
                    }
                    add(n_syl - 1, "पा॰ ३.१.३", &mut out);
                }
                "Adadi" | "adAdi" | "Juhotyadi" | "juhotyAdi" => {
                    add(0, "पा॰ ६.१.१८६", &mut out);
                    add(n_syl - 1, "पा॰ ३.१.३", &mut out);
                }
                _ => {}
            }
        }
    }
    if out.is_empty() && (slp.ends_with("An") || slp.ends_with("At") || slp.ends_with("Ati")) {
        add(0, "लेट् पा॰ ३.४.९४", &mut out);
    }
    out.into_iter().collect()
}

pub fn derive_paninian_krdanta_and_compound_accents(
    pada_deva: &str,
    lex: &mut UnifiedVedicLexicon,
) -> Vec<(Vec<String>, String)> {
    let bare = normalize_lookup_key(pada_deva);
    let n_syl = fast_syllable_count(pada_deva);
    if n_syl < 2 {
        return Vec::new();
    }
    let mut out: BTreeMap<Vec<String>, String> = BTreeMap::new();
    let morph = lex.analyze_morph(&bare);
    let slp = &morph.slp;
    let one_u = |pos: usize| -> Vec<String> {
        (0..n_syl)
            .map(|i| if i == pos { "U".to_string() } else { String::new() })
            .collect()
    };

    for k in &morph.krt_entries {
        let krt = k.krt.as_str();
        if krt.contains("ktvA") || krt == "ktva" {
            if !k.prefixes.is_empty() && slp.ends_with("ya") && n_syl >= 2 {
                out.entry(one_u(n_syl - 2)).or_insert_with(|| "लिति पा॰ ६.१.१९३".to_string());
            } else if slp.ends_with("tvA") || slp.ends_with("tvI") {
                out.entry(one_u(n_syl - 1)).or_insert_with(|| "क्त्वा पा॰ ३.१.३".to_string());
            }
        } else if krt.contains("tumun") || krt.contains("tumu~n") {
            out.entry(one_u(0)).or_insert_with(|| "नित् आद्युदात्तम् पा॰ ६.१.१९७".to_string());
        } else if krt.contains("kta") && !k.prefixes.is_empty() {
            let last_pf = k.prefixes.last().unwrap().as_str();
            let last_norm = match last_pf {
                "AN" => "A",
                "ud" => "ut",
                "nir" | "nis" => "niH",
                "dur" | "dus" => "duH",
                o => o,
            };
            let p_last = upasarga_slp_to_deva(last_pf).or_else(|| upasarga_slp_to_deva(last_norm));
            if let Some(pl) = p_last {
                if let Some(g_mks) = upasarga_accent_marks(pl) {
                    let mut prev_offset = 0usize;
                    for epf in &k.prefixes[..k.prefixes.len() - 1] {
                        let e_norm = match epf.as_str() {
                            "AN" => "A",
                            "ud" => "ut",
                            "nir" | "nis" => "niH",
                            "dur" | "dus" => "duH",
                            o => o,
                        };
                        if let Some(ep) = upasarga_slp_to_deva(epf).or_else(|| upasarga_slp_to_deva(e_norm)) {
                            prev_offset += fast_syllable_count(ep);
                        }
                    }
                    let offs = if prev_offset > 0 {
                        vec![prev_offset, prev_offset.saturating_sub(1)]
                    } else {
                        vec![0]
                    };
                    for off in offs {
                        if off + g_mks.len() <= n_syl {
                            let mut mks = vec![String::new(); n_syl];
                            for (gi, &gm) in g_mks.iter().enumerate() {
                                mks[off + gi] = gm.to_string();
                            }
                            out.entry(mks).or_insert_with(|| "गतिरनन्तरः पा॰ ६.२.४९".to_string());
                        }
                    }
                }
            }
        } else if krt.contains("kta") && k.prefixes.is_empty() {
            let end_idx = stem_final_syl_idx(&bare, n_syl);
            out.entry(one_u(end_idx)).or_insert_with(|| "क्तः प्रत्ययस्वरः पा॰ ३.१.३".to_string());
        } else if krt.contains("tfn") && k.prefixes.is_empty() {
            out.entry(one_u(0)).or_insert_with(|| "तृन् नित् आद्युदात्तम् पा॰ ६.१.१९७".to_string());
        } else if krt.contains("tfc") {
            if ["trIBiH", "trIByaH", "trIRAm"].iter().any(|e| slp.ends_with(e)) && n_syl >= 2 {
                out.entry(one_u(n_syl - 2)).or_insert_with(|| "उदात्तयणो हल्पूर्वात् पा॰ ६.१.१७४".to_string());
            } else if [
                "trA", "tre", "traH", "tri", "trI", "tryA", "tryE", "tryAH", "tryAm", "trIm", "tryoH",
            ]
            .iter()
            .any(|e| slp.ends_with(e))
                && n_syl >= 2
            {
                out.entry(one_u(n_syl - 1)).or_insert_with(|| "उदात्तयणो हल्पूर्वात् पा॰ ६.१.१७४".to_string());
            } else if n_syl >= 2 {
                let t_idx = if ["tAram", "tAraH", "tArO", "tfBiH", "tfByaH", "tFRAm"]
                    .iter()
                    .any(|e| slp.ends_with(e))
                {
                    n_syl - 2
                } else {
                    n_syl - 1
                };
                out.entry(one_u(t_idx)).or_insert_with(|| "तृच् प्रत्ययस्वरः पा॰ ३.१.३".to_string());
            }
        } else if (krt.contains("Satf") || krt == "satr")
            && !matches!(k.gana.as_str(), "Bhvadi" | "BvAdi" | "Divadi" | "divAdi")
            && !slp.contains("nt")
            && ["tI", "tIm", "tyA", "tyE", "tyAH", "tyAm", "tInAm", "tA", "te", "taH", "ti", "toH"]
                .iter()
                .any(|e| slp.ends_with(e))
        {
            let idx = if slp.ends_with("tInAm") { n_syl - 2 } else { n_syl - 1 };
            out.entry(one_u(idx)).or_insert_with(|| "शतुरनुमो नद्यजादी पा॰ ६.१.१७३".to_string());
        } else if (krt.contains("SAnac") || krt.contains("Satf") || krt == "sanac" || krt == "satr")
            && k.prefixes.is_empty()
            && k.sanadi.is_empty()
            && matches!(k.gana.as_str(), "Bhvadi" | "BvAdi" | "Divadi" | "divAdi")
            && k.prayoga == "kartari"
        {
            let rule = if matches!(k.gana.as_str(), "Divadi" | "divAdi") {
                "दिवादिभ्यः श्यन् पा॰ ३.१.६९, पा॰ ६.१.१९७"
            } else if krt.contains("SAnac") || krt == "sanac" {
                "शानच्, शप् पा॰ ३.१.६८, पा॰ ३.१.४"
            } else {
                "शतृ पा॰ ३.१.४ / ६.१.१९७"
            };
            out.entry(one_u(0)).or_insert_with(|| rule.to_string());
        } else if (krt.contains("SAnac") || krt.contains("Satf") || krt == "sanac" || krt == "satr")
            && matches!(k.prayoga.as_str(), "karmani" | "bhave" | "karmaRi" | "BAve")
        {
            let has_active_divadi = morph.krt_entries.iter().any(|d| {
                matches!(d.gana.as_str(), "Divadi" | "divAdi")
                    && d.prayoga == "kartari"
                    && d.prefixes.is_empty()
                    && d.sanadi.is_empty()
                    && (d.krt.contains("SAnac") || d.krt.contains("Satf") || d.krt == "sanac" || d.krt == "satr")
            });
            if has_active_divadi {
                continue;
            }
            let (ks, _) = fast_syllables_with_marks(pada_deva);
            for idx in (0..n_syl).rev() {
                if ks[idx].0.contains('य') {
                    out.entry(one_u(idx)).or_insert_with(|| "यक् पा॰ ३.१.६७, पा॰ ३.१.३".to_string());
                    break;
                }
            }
        } else if (krt.contains("Satf") || krt == "satr")
            && k.prefixes.is_empty()
            && k.sanadi.iter().any(|s| s == "san")
        {
            out.entry(one_u(0)).or_insert_with(|| "अभ्यस्तानामादिः पा॰ ६.१.१८९".to_string());
        }
    }

    if matches!(
        bare.as_str(),
        "दक्षिणेन" | "उत्तरेण" | "पूर्वेण" | "अपरेण" | "अधरेण" | "अन्तरेण"
    ) {
        out.entry(one_u(n_syl - 2)).or_insert_with(|| "एनप् पा॰ ५.३.३५, पा॰ ३.१.३".to_string());
    }
    if ["IyAMsaH", "IyAMsam", "IyasaH", "IyasA", "IyasI", "IyAn"]
        .iter()
        .any(|e| slp.ends_with(e))
        && n_syl >= 3
    {
        out.entry(one_u(0)).or_insert_with(|| "ईयसुन् नित् आद्युदात्तम् पा॰ ६.१.१९७".to_string());
    }
    if Regex::new(r"^(?:बृह|मह)(?:ता|ते|तः|ति|ती|तीम्|त्या|त्यै|त्याः|त्याम्)$")
        .unwrap()
        .is_match(&bare)
    {
        out.entry(one_u(n_syl - 1)).or_insert_with(|| {
            "शतुरनुमो नद्यजादी पा॰ ६.१.१७३, बृहन्महतोरुपसंख्यानम् वा॰".to_string()
        });
    }

    if pada_deva.contains('-') {
        let parts: Vec<&str> = pada_deva.split('-').filter(|p| !p.is_empty()).collect();
        if parts.len() >= 2 {
            let p0 = parts[0];
            let p_rest = parts[1..].join("-");
            let n0 = fast_syllable_count(p0);
            if matches!(p0, "अ" | "अन्") {
                out.entry(one_u(0))
                    .or_insert_with(|| "नञ्तत्पुरुषे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.२".to_string());
                if p0 == "अ"
                    && ["जर", "मर", "मित्र", "मृत"]
                        .iter()
                        .any(|st| p_rest.starts_with(st))
                    && n0 < n_syl
                {
                    out.entry(one_u(n0))
                        .or_insert_with(|| "नञो जरमरमित्रमृताः पा॰ ६.२.११६".to_string());
                }
                let end_idx = stem_final_syl_idx(&bare, n_syl);
                out.entry(one_u(end_idx))
                    .or_insert_with(|| "नञ्सुभ्याम् पा॰ ६.२.१७२".to_string());
            } else if p0 == "स" {
                out.entry(one_u(0)).or_insert_with(|| {
                    "बहुव्रीहौ प्रकृत्या पूर्वपदम् पा॰ ६.२.१, सहस्य सः पा॰ ६.३.८२".to_string()
                });
                let end_idx = stem_final_syl_idx(&bare, n_syl);
                out.entry(one_u(end_idx))
                    .or_insert_with(|| "समासस्य पा॰ ६.१.२२३".to_string());
            } else if is_upasarga_deva(p0) {
                if p0 == "सु" {
                    let end_idx = stem_final_syl_idx(&bare, n_syl);
                    out.entry(one_u(end_idx))
                        .or_insert_with(|| "नञ्सुभ्याम् पा॰ ६.२.१७२".to_string());
                    out.entry(one_u(0))
                        .or_insert_with(|| "पूर्वपदप्रकृतिस्वरः पा॰ ६.२.२".to_string());
                }
                let rest_bare = normalize_lookup_key(&p_rest);
                let mut r_hits = lex.lookup_form(&rest_bare);
                if r_hits.is_empty() {
                    for (r_mks, _, _) in lex.project_stem_accents(&rest_bare) {
                        r_hits
                            .entry(r_mks)
                            .or_default()
                            .insert("_stem".to_string(), 1);
                    }
                }
                for r_mks in r_hits.keys() {
                    if r_mks.iter().filter(|m| !m.is_empty()).count() == 1 && r_mks.len() <= n_syl {
                        let shift = n_syl - r_mks.len();
                        let mut full_mks = vec![String::new(); shift];
                        full_mks.extend(r_mks.clone());
                        out.entry(full_mks)
                            .or_insert_with(|| "गतिकारकोपपदात् कृत् पा॰ ६.२.१३९".to_string());
                    }
                }
                let is_kta_like = morph.krt_entries.iter().any(|k| k.krt.contains("kta"))
                    || (!morph.is_tinanta
                        && !["ईधे", "एधे", "रे", "इरे", "ऊचे", "आहे", "आते"]
                            .iter()
                            .any(|e| bare.ends_with(e))
                        && !["माण", "मान", "ष्यन्", "ष्यत्", "यन्त"]
                            .iter()
                            .any(|s| bare.contains(s))
                        && Regex::new(
                            r"(?:त|न|ण|ढ|ष्ट|प्त|क्त|ग्ध)(?:ः|म्|े|ौ|ाः|ान्|ै|ा|ाम्|स्य|ेन|ेण|ाय|ात्|ेषु|ेभ्यः|ानाम्)?$",
                        )
                        .unwrap()
                        .is_match(&bare));
                if is_kta_like {
                    let last_g_idx = parts[..parts.len() - 1]
                        .iter()
                        .rposition(|&p| is_upasarga_deva(p))
                        .unwrap_or(0);
                    let off: usize = parts[..last_g_idx]
                        .iter()
                        .map(|p| fast_syllable_count(p))
                        .sum();
                    if let Some(g_mks) = upasarga_accent_marks(parts[last_g_idx]) {
                        let c_offs = if off > 0 {
                            vec![off, off.saturating_sub(1)]
                        } else {
                            vec![0]
                        };
                        for cand_off in c_offs {
                            if cand_off + g_mks.len() <= n_syl {
                                let mut full = vec![String::new(); n_syl];
                                for (gi, &gm) in g_mks.iter().enumerate() {
                                    full[cand_off + gi] = gm.to_string();
                                }
                                out.entry(full)
                                    .or_insert_with(|| "गतिरनन्तरः पा॰ ६.२.४९".to_string());
                            }
                        }
                    }
                }
            } else {
                let end_idx = stem_final_syl_idx(&bare, n_syl);
                out.entry(one_u(end_idx))
                    .or_insert_with(|| "समासस्य पा॰ ६.१.२२३".to_string());
                let mut p0_hits = lex.lookup_stem(p0);
                if p0_hits.is_empty() {
                    p0_hits = lex.lookup_form(p0);
                }
                if p0_hits.is_empty() && p0.ends_with('े') && p0.chars().count() >= 2 {
                    let p0s = &p0[..p0.len() - 'े'.len_utf8()];
                    p0_hits = lex.lookup_stem(p0s);
                    if p0_hits.is_empty() {
                        p0_hits = lex.lookup_form(p0s);
                    }
                }
                if let Some((top_p0_mks, _)) =
                    p0_hits.iter().max_by_key(|(_, srcs)| srcs.values().sum::<i64>())
                {
                    if top_p0_mks.len() <= n_syl
                        && (!p0.ends_with('े') || top_p0_mks.len() == n0)
                        && top_p0_mks.iter().filter(|m| !m.is_empty()).count() == 1
                    {
                        let mut full = top_p0_mks.clone();
                        full.resize(n_syl, String::new());
                        out.entry(full)
                            .or_insert_with(|| "पूर्वपदप्रकृतिस्वरः पा॰ ६.२.१/६.२.२".to_string());
                    }
                }
                if ["पतिः", "पतिम्", "पतेः", "पत्ये", "पतौ"]
                    .iter()
                    .any(|e| bare.ends_with(e))
                    && (1..=n_syl).contains(&n0)
                {
                    let mut p0_hits2 = lex.lookup_stem(p0);
                    if p0_hits2.is_empty() {
                        p0_hits2 = lex.lookup_form(p0);
                    }
                    if let Some((top_p0, _)) =
                        p0_hits2.iter().max_by_key(|(_, srcs)| srcs.values().sum::<i64>())
                    {
                        if top_p0.len() <= n_syl
                            && top_p0.iter().filter(|m| !m.is_empty()).count() == 1
                        {
                            let mut full = top_p0.clone();
                            full.resize(n_syl, String::new());
                            out.insert(full, "पत्यावैश्वर्ये पा॰ ६.२.१८".to_string());
                        }
                    }
                }
            }
        }
    }
    out.into_iter().collect()
}

pub fn common_vedic_verbs_deva() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| {
        [
            "अस्ति", "अस्मि", "असि", "सन्ति", "आसीत्", "आसन्", "स्यात्", "स्युः", "भवति", "भवन्ति",
            "भवतु", "भवेत्", "अभवत्", "अभवन्", "बभूव", "एति", "एमि", "यन्ति", "इयात्", "अयानि",
            "आगात्", "अगात्", "अगन्", "आह", "आहुः", "उवाच", "ऊचुः", "ब्रूयात्", "ब्रवीति", "अब्रवीत्",
            "अब्रुवन्", "करोति", "कुर्वन्ति", "कुर्यात्", "अकरोत्", "अकुर्वन्", "चकार", "क्रियते",
            "क्रियन्ते", "स्पृशति", "स्पृशन्ति", "वदति", "वदेत्", "चरति", "चरन्ति", "चरिष्यामि",
            "अचारिषम्", "शकेयम्", "अशकत्", "अशकम्", "शक्नोति", "राध्यताम्", "अराधि", "सृजते",
            "सृजेत", "मेने", "जानन्ति", "विदुः", "यक्ष्यते", "यक्ष्यध्वे", "गच्छन्ति", "वसन्ति",
            "अश्नाति", "अश्नीयात्", "गृह्णन्ति", "गृह्णाति", "पचत", "शयीत", "शेते", "वर्तते",
            "पद्यते", "नयति", "णयति", "नीयन्ते", "णीयन्ते", "तनोति", "तनुते", "अतन्वत", "युनक्ति",
            "आप्नोति", "आपयति", "आपयेत्", "ररक्षुः", "अरक्षन्", "ददृशुः", "तिष्ठति", "तिष्ठन्ते",
            "दहन्ति", "यच्छति", "अयच्छन्", "सादयति", "सादयेत्", "शृणाति", "हिनस्ति", "हिंसीः",
            "हिंसीत्", "लेखीः", "स्तृणाति", "हरति", "पादयति", "रभेते", "चरेयुः", "चरान्", "वर्धयेत्",
            "कल्पते", "दधाति", "धत्ते", "जुहोति", "हूयते", "उच्यते",
        ]
        .into_iter()
        .collect()
    })
}

pub fn missing_vedic_tinantas_deva() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| {
        [
            "रिषम्", "रिषः", "रिषत्", "शयाम्", "जीवात्", "जीवीः", "अगन्म", "अक्रन्", "रक्षीः",
            "वृश्चत्", "वृश्चते", "वध्यताम्", "जयन्ताम्", "अणुदन्त", "णुद", "क्षापय", "द्विक्षत",
            "मुञ्चात्", "वावृधे", "सृजात्", "चरण्यात्", "शुन्धते", "नशम्", "पतान्", "अतान्",
            "विन्दत्", "सुवामः", "त्रायेते", "अयाव", "यासम्", "अगुः", "वपात्", "अधावयः", "अरोपयः",
            "अभरः", "विदत", "व्यथिष्ठाः", "विदेम", "अरोहः", "अदिद्विषः", "आनिषुः", "अनुदः",
            "अपद्रन्", "अवीवरथाः", "अरूरुहः", "अरुक्षः", "अवारीः", "दीपयः", "एयम्", "विदेयम्",
            "सुषूदिम",
        ]
        .into_iter()
        .collect()
    })
}

fn not_vocative_deva() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| {
        [
            "सः", "सा", "तत्", "तम्", "ते", "ताः", "तानि", "यः", "या", "यत्", "यम्", "ये", "याः",
            "एषः", "एषा", "एतत्", "एतम्", "अयम्", "इयम्", "इदम्", "अहम्", "त्वम्", "कः", "किम्",
            "सत्", "असत्", "सर्वम्", "अन्यत्", "एकम्", "द्वयम्", "सत्यम्", "अनृतम्", "व्रतम्",
            "यज्ञः", "पवित्रम्", "मिथुनम्", "वीर्यम्", "वज्रम्", "हविः", "मनः", "यशः", "वै", "एव",
            "हि", "ह", "नु", "उ", "च", "वा", "न", "अथ", "इति", "मा", "सु", "अपि", "तु", "चेत्",
            "नेत्", "अत्र", "तत्र", "यत्र", "एवम्", "तथा", "यथा", "अहो", "उत", "स्म", "इव",
        ]
        .into_iter()
        .collect()
    })
}

pub fn can_be_vocative(bare: &str, morph: &MorphInfo) -> bool {
    if !morph.voc_possible || morph.is_avyaya || not_vocative_deva().contains(bare) {
        return false;
    }
    if ["म्", "ः", "त्", "न्"].iter().any(|e| bare.ends_with(e))
        && !["देवाः", "मरुतः", "आदित्याः", "विश्वे", "अश्विना", "ब्रह्मन्", "राजन्", "आत्मन्"]
            .iter()
            .any(|e| bare.ends_with(e))
    {
        return false;
    }
    true
}

pub fn detect_clause_contexts(
    padas_bare: &[String],
    vp_clean: &str,
    lex: &mut UnifiedVedicLexicon,
    clause_ids: Option<&[usize]>,
    minor_breaks: &HashSet<usize>,
) -> Vec<ClauseContext> {
    let mut ctx: Vec<ClauseContext> = Vec::with_capacity(padas_bare.len());
    let mut sub_rule = String::new();
    let mut in_sub = false;
    let mut last_trig_idx: isize = -1;

    for (i, pd) in padas_bare.iter().enumerate() {
        let bare = normalize_lookup_key(pd);
        let prev_bare = if i > 0 {
            normalize_lookup_key(&padas_bare[i - 1])
        } else {
            String::new()
        };
        let is_start = if let Some(cids) = clause_ids {
            if cids.len() == padas_bare.len() {
                i == 0 || cids[i] != cids[i - 1]
            } else {
                i == 0 || prev_bare == "इति"
            }
        } else {
            i == 0 || prev_bare == "इति"
        };
        if is_start {
            in_sub = false;
            sub_rule.clear();
            last_trig_idx = -1;
        }
        if yad_vrtta_triggers().contains(bare.as_str()) {
            in_sub = true;
            sub_rule = "यद्वृत्तान्नित्यम् पा॰ ८.१.६६".to_string();
            last_trig_idx = i as isize;
        } else if nipata_8130_triggers().contains(bare.as_str()) {
            in_sub = true;
            sub_rule = "निपातैर्यद्यदिहन्तकुविन्नेच्चेच्चण्कच्चिद्यत्रयुक्तम् पा॰ ८.१.३०".to_string();
            last_trig_idx = i as isize;
        } else if hi_8134_triggers().contains(bare.as_str()) {
            if !in_sub {
                in_sub = true;
                sub_rule = "हि च पा॰ ८.१.३४".to_string();
                last_trig_idx = i as isize;
            }
        } else if in_sub && last_trig_idx >= 0 && (i as isize) > last_trig_idx {
            let had_sub_verb = ctx[(last_trig_idx as usize + 1)..i]
                .iter()
                .any(|c| c.seen_verb_in_sub);
            if (had_sub_verb || minor_breaks.contains(&i))
                && (correlative_stops().contains(bare.as_str())
                    || (had_sub_verb
                        && (matches!(
                            bare.as_str(),
                            "न" | "सम्" | "प्र" | "उप" | "उत्" | "वि" | "आ" | "अभि" | "निः"
                                | "प्रति" | "परि"
                        ) || ctx[i - 1].seen_verb_in_sub)))
            {
                in_sub = false;
                sub_rule.clear();
                last_trig_idx = -1;
            }
        }

        let nxt_bare = if i + 1 < padas_bare.len() {
            normalize_lookup_key(&padas_bare[i + 1])
        } else {
            String::new()
        };
        let mut is_amredita = false;
        if i > 0
            && !is_start
            && bare == prev_bare
            && !always_anudatta_enclitics().contains(bare.as_str())
            && !matches!(
                nxt_bare.as_str(),
                "वै" | "ह" | "हि" | "वा" | "तु" | "उ" | "इव" | "एव"
            )
        {
            let probe: String = bare.chars().take(3).collect();
            let esc = regex::escape(&probe);
            let pat = format!(r"{esc}[^\s,।॥—–]*[,;।॥—–]\s*{esc}");
            if !Regex::new(&pat).unwrap().is_match(vp_clean) {
                is_amredita = true;
            }
        }
        let morph = lex.analyze_morph(&bare);
        let is_non_verb_func = is_upasarga_deva(&bare)
            || always_anudatta_enclitics().contains(bare.as_str())
            || ambiguous_enclitic_accent(&bare).is_some()
            || yad_vrtta_triggers().contains(bare.as_str())
            || nipata_8130_triggers().contains(bare.as_str())
            || hi_8134_triggers().contains(bare.as_str())
            || correlative_stops().contains(bare.as_str())
            || matches!(
                bare.as_str(),
                "वै" | "एव" | "न" | "इति" | "अपः" | "आपः" | "अपि" | "अत्र" | "एतत्" | "इदम्"
                    | "अस्य" | "सविता" | "देव" | "होता" | "पोता" | "नेष्टा" | "प्रशास्ता"
            );
        let is_verb_like = !is_non_verb_func
            && (common_vedic_verbs_deva().contains(bare.as_str())
                || (morph.is_tinanta && !morph.is_subanta)
                || (!morph.tin_entries.is_empty()
                    && [
                        "ति", "ते", "न्ति", "न्ते", "मि", "सि", "यात्", "येत्", "ईत्", "ध्वे",
                        "ताम्", "न्तु", "स्यति", "स्यते",
                    ]
                    .iter()
                    .any(|e| bare.ends_with(e))));
        let post_8156 = is_verb_like && matches!(nxt_bare.as_str(), "यत्" | "यद्" | "तु");
        let post_8157 = is_verb_like
            && matches!(nxt_bare.as_str(), "चन" | "चित्" | "इव")
            && !is_upasarga_deva(&prev_bare);
        let prev_morph = if i > 0 {
            Some(lex.analyze_morph(&prev_bare))
        } else {
            None
        };
        let after_initial_voc = i > 0
            && ctx.last().is_some_and(|c| c.is_clause_start)
            && prev_morph.is_some_and(|pm| can_be_vocative(&prev_bare, &pm));
        let eff_in_sub = in_sub || (is_verb_like && nxt_bare == "हि") || post_8157;
        let eff_sub_rule = if !in_sub && is_verb_like && nxt_bare == "हि" {
            "हि च पा॰ ८.१.३४".to_string()
        } else if !in_sub && post_8157 {
            "चनचिदिवगोत्रादितद्धिताम्रेडितेष्वगतेः पा॰ ८.१.५७".to_string()
        } else if !sub_rule.is_empty() {
            sub_rule.clone()
        } else {
            "यद्वृत्तान्नित्यम् पा॰ ८.१.६६".to_string()
        };
        ctx.push(ClauseContext {
            is_clause_start: is_start,
            in_subordinate: eff_in_sub,
            sub_rule: eff_sub_rule,
            post_8156,
            post_8157,
            after_initial_voc,
            is_amredita,
            seen_verb_in_sub: in_sub && is_verb_like,
        });
    }
    ctx
}

pub fn generate_pada_candidates(
    pada_deva: &str,
    ctx: &ClauseContext,
    next_pada_deva: &str,
    lex: &mut UnifiedVedicLexicon,
    expected_n_syl: Option<usize>,
) -> Vec<PadaCandidate> {
    let bare = normalize_lookup_key(pada_deva);
    let mut n_syl = fast_syllable_count(pada_deva);
    if let Some(exp) = expected_n_syl {
        if n_syl != exp {
            n_syl = fast_syllables_with_marks(pada_deva).0.len();
        }
    }
    if n_syl == 0 {
        return Vec::new();
    }
    let zero_marks = vec![String::new(); n_syl];
    let mut cands: BTreeMap<(Vec<String>, String), PadaCandidate> = BTreeMap::new();

    let add = |marks: Vec<String>,
               prov: String,
               role: &str,
               prior_cost: f64,
               cands: &mut BTreeMap<(Vec<String>, String), PadaCandidate>| {
        if marks.len() != n_syl {
            return;
        }
        let r#ref = fast_apply_us_marks(pada_deva, &marks);
        let solid = is_solid_provenance(&prov)
            || is_solid_provenance(&prov.replace("पा\u{0970}", "पा\u{0966}"))
            || prov.contains("*MW* ŚBr.")
            || prov.contains("*Whitney*");
        let key = (marks.clone(), role.to_string());
        let replace = cands
            .get(&key)
            .is_none_or(|ex| prior_cost < ex.prior_cost);
        if replace {
            cands.insert(
                key,
                PadaCandidate {
                    r#ref,
                    marks,
                    prov,
                    role: role.to_string(),
                    solid,
                    prior_cost,
                    is_vyat: false,
                    ar: String::new(),
                },
            );
        }
    };

    let form_hits = lex.lookup_form(&bare);
    let morph = lex.analyze_morph(&bare);

    if always_anudatta_enclitics().contains(bare.as_str()) {
        let src_note = form_hits
            .get(&zero_marks)
            .map(format_corpus_prov)
            .unwrap_or_default();
        let prov = if src_note.is_empty() {
            "अनुदात्तम्, पा॰ ८.१.१८".to_string()
        } else {
            format!("अनुदात्तम्, पा॰ ८.१.१८, {src_note}")
        };
        add(zero_marks, prov, "enclitic", 0.0, &mut cands);
        return cands.into_values().collect();
    }

    if let Some(acc_slice) = ambiguous_enclitic_accent(&bare) {
        let acc_mks: Vec<String> = acc_slice.iter().map(|s| (*s).to_string()).collect();
        let src_a = form_hits
            .get(&zero_marks)
            .map(format_corpus_prov)
            .unwrap_or_default();
        let src_u = form_hits
            .get(&acc_mks)
            .map(format_corpus_prov)
            .unwrap_or_default();
        let prov_a = if src_a.is_empty() {
            "अनुदात्तम्, पा॰ ८.१.१८".to_string()
        } else {
            format!("अनुदात्तम्, पा॰ ८.१.१८, {src_a}")
        };
        add(
            zero_marks,
            prov_a,
            "enclitic",
            if ctx.is_clause_start { 50.0 } else { 0.1 },
            &mut cands,
        );
        if bare != "वा" && !src_u.is_empty() {
            add(acc_mks, src_u, "nominal", 0.15, &mut cands);
        }
        return cands.into_values().collect();
    }

    if let Some(u_slice) = upasarga_accent_marks(&bare) {
        let u_mks: Vec<String> = u_slice.iter().map(|s| (*s).to_string()).collect();
        let src_u = form_hits
            .get(&u_mks)
            .map(format_corpus_prov)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "उपसर्गः, पा॰ १.४.५९".to_string());
        add(u_mks, src_u, "gati_main", 0.05, &mut cands);
        add(
            zero_marks.clone(),
            "तिङि चोदात्तवति पा॰ ८.१.७१".to_string(),
            "gati_sub",
            if ctx.in_subordinate { 0.15 } else { 0.8 },
            &mut cands,
        );
        if !next_pada_deva.is_empty() && is_upasarga_deva(&normalize_lookup_key(next_pada_deva)) {
            add(
                zero_marks,
                "गतिर्गतौ पा॰ ८.१.७०".to_string(),
                "gati_chain",
                0.05,
                &mut cands,
            );
        }
        return cands.into_values().collect();
    }

    if anvadesha_2434().contains(bare.as_str()) {
        let src_a = form_hits
            .get(&zero_marks)
            .map(format_corpus_prov)
            .unwrap_or_default();
        let prov = if src_a.is_empty() {
            "अन्वादेशे अनुदात्तम्, पा॰ २.४.३४".to_string()
        } else {
            format!("अन्वादेशे अनुदात्तम्, पा॰ २.४.३४, {src_a}")
        };
        add(zero_marks, prov, "anvadesha", 0.05, &mut cands);
        return cands.into_values().collect();
    }
    if anvadesha_2432().contains(bare.as_str()) {
        let src_a = form_hits
            .get(&zero_marks)
            .map(format_corpus_prov)
            .unwrap_or_default();
        let prov = if src_a.is_empty() {
            "अन्वादेशे अनुदात्तम्, पा॰ २.४.३२".to_string()
        } else {
            format!("अन्वादेशे अनुदात्तम्, पा॰ २.४.३२, {src_a}")
        };
        add(zero_marks.clone(), prov, "anvadesha", 0.4, &mut cands);
    }

    let is_non_tin_nominal = pada_deva.contains('-')
        || matches!(
            bare.as_str(),
            "आपः"
                | "अपः"
                | "उलूखल-मुसले"
                | "दृषद्-उपले"
                | "सविता"
                | "देव"
                | "प्रियाः"
                | "होता"
                | "पोता"
                | "नेष्टा"
                | "प्रशास्ता"
                | "अच्छावाक"
                | "धर्ता"
                | "भर्ता"
                | "हन्ता"
                | "कर्ता"
                | "दाता"
                | "भोक्ता"
                | "वक्ता"
                | "आमयतः"
                | "आर्षयः"
                | "आस्य"
                | "सद्ये"
                | "अजानाम्"
                | "जायै"
                | "त्रायै"
                | "वर्तम्"
                | "अधा"
        )
        || (["ायै", "ायाः", "ायाम्", "ानाम्", "ीनाम्", "ूनाम्", "ेभ्यः", "ाभ्यः", "िभ्यः", "ुभ्यः", "ेषु", "ासु"]
            .iter()
            .any(|e| bare.ends_with(e))
            && bare != "यायाः")
        || [
            "uttarataH", "antarataH", "antataH", "dakziRataH", "purataH", "pfzWataH", "aBitaH",
            "paritaH", "sarvataH", "uBayataH", "anyataH", "agrataH", "maDyataH", "parataH",
            "svataH", "ekataH",
        ]
        .iter()
        .any(|e| morph.slp.ends_with(e))
        || pronominal_never_split_slp().contains(morph.slp.as_str())
        || (morph.is_subanta
            && !morph.tin_entries.is_empty()
            && morph.tin_entries.iter().all(|t| {
                (t.purusha == "maDyama" && t.vacana == "dvi")
                    || t.lakara == "lu~w"
                    || (t.lakara == "lf~N" && (bare.ends_with("स्यन्") || bare.ends_with("ष्यन्")))
            })
            && !common_vedic_verbs_deva().contains(bare.as_str()));

    let is_tin = !is_non_tin_nominal
        && (morph.is_tinanta
            || common_vedic_verbs_deva().contains(bare.as_str())
            || missing_vedic_tinantas_deva().contains(bare.as_str())
            || matches!(bare.as_str(), "भवात्" | "भुवम्" | "गमम्"));

    if is_tin {
        let has_only_lut =
            !morph.tin_entries.is_empty() && morph.tin_entries.iter().all(|t| t.lakara == "lu~w");
        let src_zero = form_hits
            .get(&zero_marks)
            .map(format_corpus_prov)
            .unwrap_or_default();
        let p_main = if src_zero.is_empty() {
            "तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८".to_string()
        } else {
            format!("तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, {src_zero}")
        };
        let is_unattested_nominal_homograph = morph.is_subanta
            && !common_vedic_verbs_deva().contains(bare.as_str())
            && !missing_vedic_tinantas_deva().contains(bare.as_str())
            && !form_hits.contains_key(&zero_marks)
            && (morph.has_non_krt_subanta
                || form_hits.keys().any(|m| m.iter().any(|x| !x.is_empty()))
                || morph.tin_entries.iter().all(|t| {
                    (t.purusha == "praTama" && t.vacana == "dvi")
                        || t.lakara == "lo~w"
                        || (t.purusha == "uttama" && t.vacana == "eka")
                }));
        if !has_only_lut {
            let main_cost = if ctx.in_subordinate || ctx.is_clause_start {
                if is_unattested_nominal_homograph { 1.4 } else { 1.2 }
            } else if is_unattested_nominal_homograph {
                0.75
            } else {
                0.05
            };
            add(zero_marks.clone(), p_main, "tinanta_main", main_cost, &mut cands);
        }

        let (sub_rule, sub_cost_base) = if has_only_lut {
            ("न लुट् पा॰ ८.१.२९".to_string(), 0.05)
        } else if ctx.is_clause_start {
            ("वाक्यादिः तिङन्तम्, पा॰ ८.१.१८".to_string(), 0.05)
        } else if ctx.in_subordinate {
            (ctx.sub_rule.clone(), 0.05)
        } else if ctx.post_8156 {
            ("यद्धितुपरं छन्दसि पा॰ ८.१.५६".to_string(), 0.65)
        } else if ctx.after_initial_voc {
            ("आमन्त्रितं पूर्वमविद्यमानवत् पा॰ ८.१.७२".to_string(), 1.0)
        } else {
            (ctx.sub_rule.clone(), 1.4)
        };
        let pan_verb_cands = derive_paninian_tinanta_accent(&bare, &morph, &sub_rule);
        let pan_verb_marks: HashSet<Vec<String>> =
            pan_verb_cands.iter().map(|(m, _)| m.clone()).collect();

        let verb_pp_srcs: HashSet<&str> = [
            "SB-M", "SB-K", "RV", "TS", "AV", "TB", "Whitney", "Lanman", "MW", "MW_SB",
        ]
        .into_iter()
        .collect();
        let verb_acc_hits: Vec<(Vec<String>, HashMap<String, i64>)> = form_hits
            .iter()
            .filter(|(mks, _)| mks.iter().any(|x| !x.is_empty()))
            .filter_map(|(mks, srcs)| {
                let filtered: HashMap<String, i64> = srcs
                    .iter()
                    .filter(|(s, _)| verb_pp_srcs.contains(s.as_str()))
                    .map(|(k, &v)| (k.clone(), v))
                    .collect();
                if filtered.is_empty() {
                    None
                } else {
                    Some((mks.clone(), filtered))
                }
            })
            .collect();
        let max_vf = verb_acc_hits
            .iter()
            .map(|(_, s)| s.values().sum::<i64>())
            .max()
            .unwrap_or(0);
        let max_vsrcs = verb_acc_hits
            .iter()
            .map(|(_, s)| s.len())
            .max()
            .unwrap_or(0);
        for (mks, srcs) in verb_acc_hits {
            let tot_v: i64 = srcs.values().sum();
            if max_vf >= 20 && tot_v < 2.max((max_vf as f64 * 0.02) as i64) {
                continue;
            }
            if tot_v == 1
                && srcs.len() == 1
                && ((!pan_verb_marks.is_empty() && !pan_verb_marks.contains(&mks))
                    || max_vsrcs >= 2
                    || max_vf >= 3)
            {
                continue;
            }
            let src_s = format_corpus_prov(&srcs);
            add(
                mks,
                format!("{sub_rule}, {src_s}"),
                "tinanta_sub",
                sub_cost_base,
                &mut cands,
            );
        }
        for (mks, prov) in pan_verb_cands {
            add(mks, prov, "tinanta_sub", sub_cost_base + 0.15, &mut cands);
        }
    }

    let is_clear_finite_verb = is_tin
        && (common_vedic_verbs_deva().contains(bare.as_str())
            || missing_vedic_tinantas_deva().contains(bare.as_str())
            || (!morph.is_subanta && !morph.is_avyaya)
            || (!morph.tin_entries.is_empty()
                && [
                    "ति", "ते", "न्ति", "न्ते", "मि", "सि", "यात्", "येत्", "ईत्", "ध्वे", "न्तु",
                    "स्यति", "स्यते",
                ]
                .iter()
                .any(|e| bare.ends_with(e))));

    let nonzero_form_hits: Vec<(&Vec<String>, &HashMap<String, i64>)> = form_hits
        .iter()
        .filter(|(mks, _)| mks.iter().any(|x| !x.is_empty()))
        .collect();
    let max_form_freq = nonzero_form_hits
        .iter()
        .map(|(_, s)| s.values().sum::<i64>())
        .max()
        .unwrap_or(0);
    let sv_glide_re = Regex::new(r"्[यव][ािीुूृेैोौःंँ]*$").unwrap();
    let sv_pre_re = Regex::new(r"(.{0,6})\u{1cd9}").unwrap();

    if !is_clear_finite_verb {
        for &(mks, srcs) in &nonzero_form_hits {
            if mks.iter().any(|x| x == "S") {
                let rendered = fast_apply_us_marks(&bare, mks);
                if sv_pre_re
                    .captures_iter(&rendered)
                    .any(|c| !sv_glide_re.is_match(&c[1]))
                {
                    continue;
                }
            }
            let tot: i64 = srcs.values().sum();
            if max_form_freq >= 100
                && tot < (max_form_freq as f64 * 0.03) as i64
                && !["VS-M", "VS-K", "VS"].iter().any(|k| srcs.contains_key(*k))
            {
                continue;
            }
            if max_form_freq >= 25 && tot < 2.max((max_form_freq as f64 * 0.02) as i64) {
                continue;
            }
            let prov = format_corpus_prov(srcs);
            let mut bonus = 0.0;
            if srcs.contains_key("SB-M") {
                bonus -= 0.14;
            }
            if srcs.contains_key("VS-M") || srcs.contains_key("VS-K") || srcs.contains_key("VS") {
                bonus -= 0.12;
            }
            if ["SB-M", "RV", "TS", "AV", "TB"]
                .iter()
                .filter(|k| srcs.contains_key(**k))
                .count()
                >= 2
            {
                bonus -= 0.1;
            }
            let prior = 0.15 - ((1.0 + tot as f64).ln() * 0.04).min(0.2) + bonus;
            add(mks.clone(), prov, "nominal", prior, &mut cands);
        }
    }

    if !is_tin && nonzero_form_hits.is_empty() {
        if let Some(z_srcs) = form_hits.get(&zero_marks) {
            if ["SB-M", "SB-K", "TS", "RV", "AV", "TB", "VS-M", "VS-K", "VS"]
                .iter()
                .any(|k| z_srcs.contains_key(*k))
                && morph.voc_possible
                && !morph.has_non_voc_subanta
                && !ctx.is_clause_start
            {
                let vn_rule = if ctx.after_initial_voc {
                    "नामन्त्रिते समानाधिकरणे सामान्यवचनम्, पा॰ ८.१.७३, पा॰ ८.१.१९"
                } else {
                    "अपादादिः आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९"
                };
                add(
                    zero_marks.clone(),
                    format!("{vn_rule}, {}", format_corpus_prov(z_srcs)),
                    "voc_noninit",
                    0.35,
                    &mut cands,
                );
            }
        }
    }

    if !is_clear_finite_verb && max_form_freq < 50 {
        for (mks, prov, _) in lex.project_stem_accents(&bare) {
            let prior = if prov.contains("*Macdonell*")
                || prov.contains("*Lanman*")
                || prov.contains("*MW* ŚBr.")
            {
                0.35
            } else {
                0.55
            };
            add(mks, prov, "nominal", prior, &mut cands);
        }
    }

    if !is_clear_finite_verb {
        for (mks, prov) in derive_paninian_krdanta_and_compound_accents(pada_deva, lex) {
            let prior = if prov == "समासस्य पा॰ ६.१.२२३"
                && (pada_deva.starts_with("स-") || pada_deva.starts_with("स᳓-"))
            {
                0.48
            } else {
                0.45
            };
            add(mks, prov, "compound", prior, &mut cands);
        }
    }

    if can_be_vocative(&bare, &morph) && (!is_tin || morph.voc_possible) {
        let mut voc_init_mks = vec![String::new(); n_syl];
        voc_init_mks[0] = "U".to_string();
        let src_vi = form_hits
            .get(&voc_init_mks)
            .map(format_corpus_prov)
            .unwrap_or_default();
        let (prov_vi_base, vi_cost, vn_rule, vn_cost) =
            if ctx.after_initial_voc && !ctx.is_clause_start {
                (
                    "आमन्त्रितं पूर्वमविद्यमानवत्, पा॰ ८.१.७२, पा॰ ६.१.१९८",
                    2.2,
                    "नामन्त्रिते समानाधिकरणे सामान्यवचनम्, पा॰ ८.१.७३, पा॰ ८.१.१९",
                    2.5,
                )
            } else {
                (
                    "पादादिः आमन्त्रितम् आद्युदात्तम्, पा॰ ६.१.१९८",
                    if ctx.is_clause_start { 1.8 } else { 8.0 },
                    "अपादादिः आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९",
                    if ctx.is_clause_start { 8.0 } else { 4.5 },
                )
            };
        let prov_vi = if src_vi.is_empty() {
            prov_vi_base.to_string()
        } else {
            format!("{prov_vi_base}, {src_vi}")
        };
        add(voc_init_mks, prov_vi, "voc_init", vi_cost, &mut cands);
        let src_vn = form_hits
            .get(&zero_marks)
            .map(format_corpus_prov)
            .unwrap_or_default();
        let prov_vn = if src_vn.is_empty() {
            vn_rule.to_string()
        } else {
            format!("{vn_rule}, {src_vn}")
        };
        add(zero_marks.clone(), prov_vn, "voc_noninit", vn_cost, &mut cands);
    }

    if ctx.is_amredita {
        let src_am = form_hits
            .get(&zero_marks)
            .map(format_corpus_prov)
            .unwrap_or_default();
        let prov_am = if src_am.is_empty() {
            "आम्रेडितम् अनुदात्तम्, पा॰ ८.१.३".to_string()
        } else {
            format!("आम्रेडितम् अनुदात्तम्, पा॰ ८.१.३, {src_am}")
        };
        add(zero_marks, prov_am, "amredita", 0.1, &mut cands);
    }

    if cands.is_empty() {
        for idx in 0..n_syl {
            let mks: Vec<String> = (0..n_syl)
                .map(|i| if i == idx { "U".to_string() } else { String::new() })
                .collect();
            add(
                mks,
                "अनाम्नातम् (अनुमानम्)".to_string(),
                "guess",
                3.0,
                &mut cands,
            );
        }
    }

    cands.into_values().collect()
}
