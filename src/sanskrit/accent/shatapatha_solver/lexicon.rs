//! `UnifiedVedicLexicon` and `vidyut-kosha` morphological analyzer for `shatapatha_solver`.

use md_curation::content_processor::{details::common as details_common, section_helper};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use unicode_normalization::UnicodeNormalization;
use vidyut_kosha::entries::{PadaEntry, PratipadikaEntry};
use walkdir::WalkDir;

use super::{
    always_anudatta_enclitics, classical_padapatha_to_us, deva_to_slp, fast_scan_deva_marks_and_glides,
    fast_syllable_count, iast_accented_to_deva_us, is_dual_accent_word, is_valid_compound_hyphenation,
    join_virama_vowels, kanva_orth_alias, mw_deva_to_us, normalize_lookup_key,
    sb_function_words_slp, slp_anusvara_to_homorganic, slp_homorganic_to_anusvara, slp_to_deva,
    syllable_has_jatya_glide, us_padasvara_to_entry, DEFAULT_DICT_ROOT, DEFAULT_SB_M_DIR,
    DEFAULT_TB_DIR, DEFAULT_VS_DIR, DEFAULT_VS_K_DIR, US_SVARITA, US_UDATTA,
};
use crate::sanskrit::accent::kosha::kosha_get_slp;
use crate::sanskrit::accent::provenance::{
    collect_include_leaf_blocks, extract_js_include_url,
};
use crate::sanskrit::accent::reconciler::{
    clean_vs_summary, find_js_include_spans, has_us_accents, parse_padapatha_items,
};
use crate::sanskrit::hyphenator::lexicon::word_count_slp1;

pub const LEXICON_CACHE_VERSION: u32 = 12;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TinInfo {
    pub prefixes: Vec<String>,
    pub clean_text: String,
    pub gana: String,
    pub sanadi: Vec<String>,
    pub prayoga: String,
    pub lakara: String,
    pub purusha: String,
    pub vacana: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct KrtInfo {
    pub prefixes: Vec<String>,
    pub clean_text: String,
    pub gana: String,
    pub sanadi: Vec<String>,
    pub krt: String,
    pub prayoga: String,
    pub lakara: String,
    pub vibhakti: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MorphInfo {
    pub slp: String,
    pub is_tinanta: bool,
    pub is_subanta: bool,
    pub is_krdanta: bool,
    pub is_avyaya: bool,
    pub has_non_krt_subanta: bool,
    pub has_non_voc_subanta: bool,
    pub is_stri_prathama_eka: bool,
    pub tin_entries: Vec<TinInfo>,
    pub sub_stems: Vec<String>,
    pub krt_entries: Vec<KrtInfo>,
    pub voc_possible: bool,
}

pub type AccentSourceMap = HashMap<Vec<String>, HashMap<String, i64>>;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct UnifiedVedicLexicon {
    pub form_accents: HashMap<String, AccentSourceMap>,
    pub form_hyphens: HashMap<String, String>,
    pub stem_accents: HashMap<String, AccentSourceMap>,
    pub stem_hyphens: HashMap<String, String>,
    pub slp_vocab: HashMap<String, i64>,
    pub vs_mantra_tokens: HashMap<String, HashMap<Vec<String>, i64>>,
    pub slp_stems: HashSet<String>,

    #[serde(skip)]
    morph_cache: HashMap<String, MorphInfo>,
    #[serde(skip)]
    word_score_cache: HashMap<String, i64>,
    #[serde(skip)]
    pub(crate) prefixed_tin_cache: HashMap<String, Option<Vec<String>>>,
}

fn deva_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[\u{0905}-\u{0939}\u{0950}]").unwrap())
}

fn declension_tails_by_len() -> &'static Vec<(usize, HashMap<&'static str, Vec<&'static str>>)> {
    static T: OnceLock<Vec<(usize, HashMap<&'static str, Vec<&'static str>>)>> = OnceLock::new();
    T.get_or_init(|| {
        let tails: &[(&str, &[&str])] = &[
            ("AnAm", &["a", "A", "an"]),
            ("ARAm", &["a", "A", "an"]),
            ("eByaH", &["a"]),
            ("AByAm", &["a", "A"]),
            ("AByaH", &["A"]),
            ("ABiH", &["A"]),
            ("asya", &["a"]),
            ("AyAH", &["A"]),
            ("AyAm", &["A"]),
            ("AyE", &["A"]),
            ("Aya", &["a"]),
            ("ena", &["a"]),
            ("eRa", &["a"]),
            ("ezu", &["a"]),
            ("Asu", &["A"]),
            ("ayA", &["A"]),
            ("ayoH", &["a", "A"]),
            ("Ani", &["a", "as", "an"]),
            ("ARi", &["a", "as", "an"]),
            ("aBiH", &["as"]),
            ("iByaH", &["i"]),
            ("iBiH", &["i"]),
            ("IByaH", &["I"]),
            ("IByAm", &["I"]),
            ("IBiH", &["I"]),
            ("Izu", &["I"]),
            ("InAm", &["i", "I"]),
            ("izu", &["i"]),
            ("inA", &["i"]),
            ("aye", &["i"]),
            ("ayaH", &["i"]),
            ("uByaH", &["u"]),
            ("uBiH", &["u"]),
            ("UnAm", &["u", "U"]),
            ("uzu", &["u"]),
            ("unA", &["u"]),
            ("ave", &["u"]),
            ("avaH", &["u"]),
            ("tAram", &["tf"]),
            ("tAraH", &["tf"]),
            ("tArO", &["tf"]),
            ("tFR", &["tf"]),
            ("tfBiH", &["tf"]),
            ("tfByaH", &["tf"]),
            ("tFRAm", &["tf"]),
            ("aMsaH", &["as", "yas"]),
            ("AMsaH", &["as", "yas"]),
            ("AMsam", &["as", "yas"]),
            ("AMsO", &["as", "yas"]),
            ("AMsi", &["as"]),
            ("IyAMsaH", &["Iyas"]),
            ("IyAMsam", &["Iyas"]),
            ("IyasaH", &["Iyas"]),
            ("IyasA", &["Iyas"]),
            ("asu", &["at", "as", "an"]),
            ("atsu", &["at"]),
            ("adBiH", &["at"]),
            ("antaH", &["at"]),
            ("antam", &["at"]),
            ("antaM", &["at"]),
            ("AH", &["a", "A", "as"]),
            ("An", &["a"]),
            ("At", &["a"]),
            ("Am", &["A"]),
            ("EH", &["a"]),
            ("aH", &["a", "as"]),
            ("am", &["a"]),
            ("iH", &["i"]),
            ("im", &["i"]),
            ("In", &["i"]),
            ("IH", &["I"]),
            ("uH", &["u"]),
            ("um", &["u"]),
            ("Un", &["u"]),
            ("eH", &["i"]),
            ("oH", &["u"]),
            ("A", &["a", "A", "tf"]),
            ("e", &["a", "A"]),
            ("O", &["a"]),
            ("I", &["I", "i"]),
            ("Im", &["I"]),
            ("yAH", &["I", "i"]),
            ("yAm", &["I", "i"]),
            ("yE", &["I", "i"]),
            ("yA", &["I", "i"]),
            ("a", &["a"]),
        ];
        let mut by_len: BTreeMap<usize, HashMap<&'static str, Vec<&'static str>>> = BTreeMap::new();
        for &(tail, fins) in tails {
            let entry = by_len.entry(tail.len()).or_default().entry(tail).or_default();
            for &f in fins {
                if !entry.contains(&f) {
                    entry.push(f);
                }
            }
        }
        by_len.into_iter().rev().collect()
    })
}

pub fn never_single_pada_slp() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| {
        [
            "cEva", "nEva", "nEnam", "nEnaM", "nAtra", "nAnyaH", "nAnyat", "nAparam", "etadDa",
            "tadu", "yadu", "yadve", "yadvA", "tadyat", "tadyad", "evAsya", "evAsmi", "evEtat",
            "evEtad", "evEzaH", "evEza", "tasmAdvA", "tatpraTamena", "vApaH", "tA", "gfhA", "no",
            "so", "yo", "aTAtaH", "aTEnam", "aTEtat", "At", "Im", "sIm", "hAH", "udA", "upA",
            "samA", "prA", "vyA", "aByA", "pratyA", "ARaH", "ARo", "ARam", "aRaH", "uto",
        ]
        .into_iter()
        .collect()
    })
}

const FUSED_PREFIX_BLOCK_SLP: &[&str] = &[
    "tat", "tad", "yat", "yad", "etad", "etat", "tasmAt", "tasmAd", "cEv", "nEv", "nEn", "evA",
    "evE", "yadv", "tadv",
];

impl UnifiedVedicLexicon {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_form(
        &mut self,
        key: &str,
        marks: Vec<String>,
        source: &str,
        freq: i64,
        hyph: Option<&str>,
    ) {
        if key.is_empty() || marks.is_empty() {
            return;
        }
        let by_marks = self.form_accents.entry(key.to_string()).or_default();
        let by_src = by_marks.entry(marks).or_default();
        *by_src.entry(source.to_string()).or_insert(0) += freq;
        if let Some(h) = hyph {
            self.form_hyphens
                .entry(key.to_string())
                .or_insert_with(|| h.to_string());
        }
    }

    pub fn add_stem(
        &mut self,
        key: &str,
        marks: Vec<String>,
        source: &str,
        freq: i64,
        hyph: Option<&str>,
    ) {
        if key.is_empty() || marks.is_empty() {
            return;
        }
        let by_marks = self.stem_accents.entry(key.to_string()).or_default();
        let by_src = by_marks.entry(marks).or_default();
        *by_src.entry(source.to_string()).or_default() += freq;
        if let Some(h) = hyph {
            self.stem_hyphens
                .entry(key.to_string())
                .or_insert_with(|| h.to_string());
        }
    }

    pub fn load_or_build(include_sb_m: bool, force_rebuild: bool) -> Self {
        static CACHE_BASE: OnceLock<Mutex<Option<UnifiedVedicLexicon>>> = OnceLock::new();
        static CACHE_SBM: OnceLock<Mutex<Option<UnifiedVedicLexicon>>> = OnceLock::new();
        let slot = if include_sb_m {
            CACHE_SBM.get_or_init(|| Mutex::new(None))
        } else {
            CACHE_BASE.get_or_init(|| Mutex::new(None))
        };
        if !force_rebuild {
            if let Ok(g) = slot.lock() {
                if let Some(lex) = g.as_ref() {
                    return lex.clone();
                }
            }
        }

        let cache_dir = std::env::var("XDG_CACHE_HOME")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| crate::hugo_site::expanduser("~/.cache"));
        let fname = if include_sb_m {
            format!("unified_vedic_lexicon_sbm_v{LEXICON_CACHE_VERSION}.json")
        } else {
            format!("unified_vedic_lexicon_v{LEXICON_CACHE_VERSION}.json")
        };
        let cache_path = Path::new(&cache_dir).join("doc_curation").join(fname);

        if !force_rebuild && cache_path.is_file() {
            if let Ok(raw) = fs::read_to_string(&cache_path) {
                if let Ok(lex) = serde_json::from_str::<UnifiedVedicLexicon>(&raw) {
                    if let Ok(mut g) = slot.lock() {
                        *g = Some(lex.clone());
                    }
                    return lex;
                }
            }
        }

        let mut lex = Self::build(
            DEFAULT_DICT_ROOT,
            DEFAULT_VS_DIR,
            DEFAULT_VS_K_DIR,
            DEFAULT_TB_DIR,
            DEFAULT_SB_M_DIR,
            include_sb_m,
        );
        lex.ensure_slp_stems();
        if let Some(par) = cache_path.parent() {
            let _ = fs::create_dir_all(par);
        }
        let tmp_path = cache_path.with_extension("json.tmp");
        if let Ok(json_str) = serde_json::to_string(&lex) {
            if fs::write(&tmp_path, json_str).is_ok() {
                let _ = fs::rename(&tmp_path, &cache_path);
            }
        }
        if let Ok(mut g) = slot.lock() {
            *g = Some(lex.clone());
        }
        lex
    }

    pub fn build(
        dict_root: &str,
        vs_dir: &str,
        vs_k_dir: &str,
        tb_dir: &str,
        sb_m_dir: &str,
        include_sb_m: bool,
    ) -> Self {
        let mut lex = Self::new();
        for (tag, rel) in [
            ("RV", "stardict-sanskrit-kAvya/rv-padasvara-dev/rv-padasvara-dev.babylon"),
            ("TS", "stardict-sanskrit-kAvya/kyv-ts-padasvara/kyv-ts-padasvara.babylon"),
            ("AV", "stardict-sanskrit-kAvya/av-padasvara/av-padasvara.babylon"),
        ] {
            let p = Path::new(dict_root).join(rel);
            if p.is_file() {
                lex.ingest_padasvara_babylon(&p, tag);
            }
        }
        if !vs_dir.is_empty() && Path::new(vs_dir).is_dir() {
            lex.ingest_vs_corpus(Path::new(vs_dir), "VS-M");
        }
        if !vs_k_dir.is_empty() && Path::new(vs_k_dir).is_dir() {
            lex.ingest_vs_k_corpus(Path::new(vs_k_dir), "VS-K");
        }
        if !tb_dir.is_empty() && Path::new(tb_dir).is_dir() {
            lex.ingest_ta_tb_corpus(Path::new(tb_dir), "TB");
        }
        if include_sb_m && !sb_m_dir.is_empty() && Path::new(sb_m_dir).is_dir() {
            lex.ingest_ta_tb_corpus(Path::new(sb_m_dir), "SB-M");
        }

        let mw_p = Path::new(dict_root).join("stardict-sanskrit/sa-head/en-entries/mw-cologne/mw-cologne.babylon");
        if mw_p.is_file() {
            lex.ingest_mw_babylon(&mw_p);
        }
        let md_p = Path::new(dict_root).join("stardict-sanskrit/sa-head/en-entries/macdonell/macdonell.babylon");
        if md_p.is_file() {
            lex.ingest_iast_dict_babylon(&md_p, "Macdonell");
        }
        let lan_p = Path::new(dict_root).join("stardict-sanskrit/sa-head/en-entries/lanman/lanman.babylon");
        if lan_p.is_file() {
            lex.ingest_iast_dict_babylon(&lan_p, "Lanman");
        }
        let wh_p = Path::new(dict_root).join("stardict-sanskrit/sa-head/en-entries/whitney-roots/whitney-roots.babylon");
        if wh_p.is_file() {
            lex.ingest_whitney_roots(&wh_p);
        }

        let pp_sources: HashSet<&str> = [
            "RV", "TS", "AV", "TB", "SB-M", "Whitney", "Lanman", "MW", "MW_SB",
        ]
        .into_iter()
        .collect();
        let non_alpha = Regex::new(r"[^a-zA-Z]").unwrap();
        let mut slp_vocab: HashMap<String, i64> = HashMap::new();
        for (w_deva, by_marks) in &lex.form_accents {
            let total_f: i64 = by_marks
                .values()
                .flat_map(|srcs| srcs.iter())
                .filter(|(src, _)| pp_sources.contains(src.as_str()))
                .map(|(_, &freq)| freq)
                .sum();
            if total_f <= 0 {
                continue;
            }
            let slp_w = deva_to_slp(w_deva);
            if !slp_w.is_empty() && !non_alpha.is_match(&slp_w) {
                *slp_vocab.entry(slp_w).or_insert(0) += total_f;
            }
        }
        for &fw in sb_function_words_slp() {
            let entry = slp_vocab.entry(fw.to_string()).or_insert(0);
            if *entry < 500 {
                *entry = 500;
            }
        }
        lex.slp_vocab = slp_vocab;
        lex.ensure_slp_stems();
        lex
    }

    fn ingest_padasvara_babylon(&mut self, path: &Path, tag: &str) {
        let Ok(raw) = fs::read_to_string(path) else {
            return;
        };
        let is_us = raw.contains(US_UDATTA) || raw.contains(US_SVARITA);
        let freq_re = Regex::new(r"^([^\s(]+)\s*\((\d+)\)").unwrap();
        for ent in raw.split("\n\n") {
            if ent.is_empty() || ent.starts_with('#') {
                continue;
            }
            let Some((head, body)) = ent.split_once('\n') else {
                continue;
            };
            if head.is_empty() || body.is_empty() || head.starts_with('#') {
                continue;
            }
            let first_seg = body.split("<br>").next().unwrap_or("").trim();
            let Some(caps) = freq_re.captures(first_seg) else {
                continue;
            };
            let form_raw = &caps[1];
            let Ok(freq) = caps[2].parse::<i64>() else {
                continue;
            };
            let conv = if is_us {
                us_padasvara_to_entry(form_raw)
            } else {
                classical_padapatha_to_us(form_raw)
            };
            let Some((key, marks, hyph)) = conv else {
                continue;
            };
            self.add_form(&key, marks.clone(), tag, freq, hyph.as_deref());
            if is_us && form_raw.contains('-') {
                let mut seen_hw = HashSet::new();
                seen_hw.insert(key.clone());
                for hw in head.split('|') {
                    if !deva_re().is_match(hw) {
                        continue;
                    }
                    let hb = normalize_lookup_key(hw);
                    if !hb.is_empty()
                        && !seen_hw.contains(&hb)
                        && fast_scan_deva_marks_and_glides(&hb).len() == marks.len()
                        && (!(key.ends_with('ः') || key.ends_with('्'))
                            || hb.ends_with('ः')
                            || hb.ends_with('्'))
                    {
                        seen_hw.insert(hb.clone());
                        self.add_form(&hb, marks.clone(), tag, freq, hyph.as_deref());
                    }
                }
            }
        }
    }

    fn ingest_vs_corpus(&mut self, vs_dir: &Path, tag: &str) {
        let tok_re = Regex::new(r"[\u{0900}-\u{0963}\u{0971}-\u{097f}\u{1cd0}-\u{1cff}\-]+").unwrap();
        let noise_re = Regex::new(r"(?s)\+\+\+.*?\+\+\+|\[\^[^\]]+\]|<[^>]+>").unwrap();
        let us_params = sanscript::accent::UsAccentParams {
            pauses: r"[।॥,;]+".to_string(),
            ..sanscript::accent::UsAccentParams::default()
        };
        let mut files: Vec<_> = WalkDir::new(vs_dir)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file())
            .map(|e| e.into_path())
            .filter(|p| {
                p.extension().and_then(|s| s.to_str()) == Some("md")
                    && p.file_name().and_then(|s| s.to_str()) != Some("_index.md")
            })
            .collect();
        files.sort();
        for fp in files {
            let Ok(txt) = fs::read_to_string(&fp) else {
                continue;
            };
            let secs = section_helper::split_raw_sections(
                &txt, 2, None, None, true, false, false, true, false,
            )
            .unwrap_or_default();
            for sec in secs {
                let blocks = details_common::parse_details(&sec.raw, None, false, false, false, true)
                    .unwrap_or_default();
                let chosen = blocks
                    .iter()
                    .find(|b| {
                        clean_vs_summary(&b.title).contains("मूलम्")
                            && (b.body_raw.contains('\u{0951}') || b.body_raw.contains('\u{0952}'))
                    })
                    .or_else(|| {
                        blocks.iter().find(|b| {
                            clean_vs_summary(&b.title).contains("विश्वास-प्रस्तुतिः")
                                && (b.body_raw.contains('\u{0951}') || b.body_raw.contains('\u{0952}'))
                        })
                    });
                let Some(blk) = chosen else {
                    continue;
                };
                let clean = noise_re.replace_all(&blk.body_raw, " ");
                let us_txt = sanscript::accent::to_us_accents(&clean, &us_params);
                for m in tok_re.find_iter(&us_txt) {
                    let tok = m.as_str();
                    if tok.contains('ऽ') || !deva_re().is_match(tok) {
                        continue;
                    }
                    let bare = normalize_lookup_key(tok);
                    if bare.chars().count() < 2 {
                        continue;
                    }
                    let scanned = fast_scan_deva_marks_and_glides(&tok.replace('-', ""));
                    if scanned.is_empty() {
                        continue;
                    }
                    let mks: Vec<String> = scanned
                        .into_iter()
                        .map(|(sm, _)| {
                            if sm.contains(US_SVARITA) {
                                "S".to_string()
                            } else if sm.contains(US_UDATTA) {
                                "U".to_string()
                            } else {
                                String::new()
                            }
                        })
                        .collect();
                    let n_acc = mks.iter().filter(|x| !x.is_empty()).count();
                    if n_acc == 1 || (n_acc == 0 && always_anudatta_enclitics().contains(bare.as_str())) {
                        self.add_form(&bare, mks, tag, 1, None);
                    }
                }
            }
        }
    }

    fn ingest_vs_k_corpus(&mut self, vs_k_dir: &Path, tag: &str) {
        let tok_re = Regex::new(r"[\u{0900}-\u{0963}\u{0971}-\u{097f}\u{1cd0}-\u{1cff}\-]+").unwrap();
        let noise_re = Regex::new(r"(?s)\+\+\+.*?\+\+\+|\[\^[^\]]+\]|<[^>]+>").unwrap();
        let sug_re = Regex::new(r"\[\[([^|\]]+)\|([^\]]+)\]\]").unwrap();
        let us_params = sanscript::accent::UsAccentParams {
            pauses: r"[।॥,;]+".to_string(),
            ..sanscript::accent::UsAccentParams::default()
        };
        let mut files: Vec<_> = WalkDir::new(vs_k_dir)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file())
            .map(|e| e.into_path())
            .filter(|p| {
                p.extension().and_then(|s| s.to_str()) == Some("md")
                    && !matches!(
                        p.file_name().and_then(|s| s.to_str()),
                        Some("_index.md" | "file_list.md")
                    )
            })
            .collect();
        files.sort();
        for fp in files {
            let Ok(txt) = fs::read_to_string(&fp) else {
                continue;
            };
            let blocks = details_common::parse_details(&txt, None, false, false, false, true)
                .unwrap_or_default();
            let mut us_bodies: Vec<String> = blocks
                .iter()
                .filter(|b| b.title.starts_with("विश्वास-प्रस्तुतिः") && has_us_accents(&b.body_raw))
                .map(|b| {
                    let c = noise_re.replace_all(&b.body_raw, " ");
                    sug_re.replace_all(&c, "$2").into_owned()
                })
                .collect();
            if us_bodies.is_empty() {
                for b in &blocks {
                    if b.title.starts_with("मूलम्")
                        && (b.body_raw.contains('\u{0951}') || b.body_raw.contains('\u{0952}'))
                    {
                        let c = noise_re.replace_all(&b.body_raw, " ");
                        us_bodies.push(sanscript::accent::to_us_accents(&c, &us_params));
                    }
                }
            }
            for us_txt in us_bodies {
                for m in tok_re.find_iter(&us_txt) {
                    let tok = m.as_str();
                    if tok.contains('ऽ') || !deva_re().is_match(tok) {
                        continue;
                    }
                    let bare = normalize_lookup_key(tok);
                    if bare.chars().count() < 2 {
                        continue;
                    }
                    let scanned = fast_scan_deva_marks_and_glides(&tok.replace('-', ""));
                    if scanned.is_empty() {
                        continue;
                    }
                    let mks: Vec<String> = scanned
                        .into_iter()
                        .map(|(sm, _)| {
                            if sm.contains(US_SVARITA) {
                                "S".to_string()
                            } else if sm.contains(US_UDATTA) {
                                "U".to_string()
                            } else {
                                String::new()
                            }
                        })
                        .collect();
                    let n_acc = mks.iter().filter(|x| !x.is_empty()).count();
                    if n_acc == 1 || (n_acc == 0 && always_anudatta_enclitics().contains(bare.as_str())) {
                        self.add_form(&bare, mks, tag, 1, None);
                    }
                }
            }
        }
    }

    fn ingest_ta_tb_corpus(&mut self, root_dir: &Path, tag: &str) {
        let tok_re = Regex::new(r"[\u{0900}-\u{0963}\u{0971}-\u{097f}\u{1cd0}-\u{1cff}\-]+").unwrap();
        let pp_sep = Regex::new(r"[।॥\s]+").unwrap();
        let noise_re = Regex::new(r"(?s)\+\+\+.*?\+\+\+|\[\^[^\]]+\]").unwrap();
        let sug_re = Regex::new(r"\[\[([^|\]]+)\|([^\]]+)\]\]").unwrap();
        let strip_acc = Regex::new(r"[\u{0951}\u{0952}\u{1cd0}-\u{1cff}]").unwrap();

        let mut files: Vec<_> = WalkDir::new(root_dir)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file())
            .map(|e| e.into_path())
            .filter(|p| {
                p.extension().and_then(|s| s.to_str()) == Some("md")
                    && !matches!(
                        p.file_name().and_then(|s| s.to_str()),
                        Some("_index.md" | "file_list.md")
                    )
            })
            .collect();
        files.sort();
        for fp in files {
            let Ok(txt) = fs::read_to_string(&fp) else {
                continue;
            };
            let secs = section_helper::split_raw_sections(
                &txt, 2, None, None, true, false, false, true, false,
            )
            .unwrap_or_default();
            for sec in secs {
                let inc_spans = find_js_include_spans(&sec.raw);
                let mut blocks: Vec<(String, String)> =
                    details_common::parse_details(&sec.raw, None, false, true, false, true)
                        .unwrap_or_default()
                        .into_iter()
                        .map(|b| (b.title, b.body_raw))
                        .collect();
                if matches!(tag, "SB-M" | "TB" | "TS") {
                    let cmap = md_curation::charmap::CharMap::new(&sec.raw);
                    for (a_ch, _) in inc_spans {
                        let a = cmap.byte_index(a_ch);
                        if a >= sec.raw.len() { continue; }
                        if let Some(rel_gt) = sec.raw[a..].find('>') {
                            if let Some(u) = extract_js_include_url(&sec.raw[a..a + rel_gt + 1]) {
                                for (ih, ib, su) in
                                    collect_include_leaf_blocks(&u, "/home/vvasuki/gitland/vishvAsa", 0)
                                {
                                    if ih.starts_with("विश्वास-प्रस्तुतिः")
                                        && !su.contains("/sarvASh_TIkAH/")
                                    {
                                        blocks.push((ih, ib));
                                    } else if ih.starts_with("पद-पाठः (यान्त्रिकः") {
                                        let ok = if tag == "SB-M" {
                                            ih.contains("माध्यन्दिन")
                                                || (su.contains("/shatapatha-brAhmaNam/")
                                                    && !ih.contains("काण्व"))
                                        } else if tag == "TB" {
                                            ih.contains("तैत्तिरीय-ब्राह्मणम्")
                                                || (su.contains("/brAhmaNam/")
                                                    && !su.contains("/shatapatha-brAhmaNam/")
                                                    && !ih.contains("माध्यन्दिन")
                                                    && !ih.contains("काण्व"))
                                        } else {
                                            false
                                        };
                                        if ok {
                                            blocks.push((ih, ib));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                if blocks.is_empty() {
                    continue;
                }
                let pp_trad: Vec<&str> = blocks
                    .iter()
                    .filter(|(h, _)| h == "पद-पाठः")
                    .map(|(_, b)| b.as_str())
                    .collect();
                let pp_mech: Vec<&str> = blocks
                    .iter()
                    .filter(|(h, _)| h.starts_with("पद-पाठः (यान्त्रिकः"))
                    .map(|(_, b)| b.as_str())
                    .collect();
                let vp_us: Vec<&str> = blocks
                    .iter()
                    .filter(|(h, b)| h.starts_with("विश्वास-प्रस्तुतिः") && has_us_accents(b))
                    .map(|(_, b)| b.as_str())
                    .collect();

                if !pp_trad.is_empty() {
                    for body in pp_trad {
                        for piece in pp_sep.split(body) {
                            if let Some((k, mks, hyph)) = classical_padapatha_to_us(piece) {
                                self.add_form(&k, mks, tag, 1, hyph.as_deref());
                            }
                        }
                    }
                } else if !pp_mech.is_empty() {
                    for body in pp_mech {
                        for it in parse_padapatha_items(body) {
                            if !it.solid || it.r#ref.contains('?') || !deva_re().is_match(&it.r#ref) {
                                continue;
                            }
                            let bare = normalize_lookup_key(&it.r#ref);
                            let scanned = fast_scan_deva_marks_and_glides(&it.r#ref.replace('-', ""));
                            if scanned.is_empty() {
                                continue;
                            }
                            let mks: Vec<String> = scanned
                                .into_iter()
                                .map(|(sm, _)| {
                                    if sm.contains(US_SVARITA) {
                                        "S".to_string()
                                    } else if sm.contains(US_UDATTA) {
                                        "U".to_string()
                                    } else {
                                        String::new()
                                    }
                                })
                                .collect();
                            let n_acc = mks.iter().filter(|x| !x.is_empty()).count();
                            if n_acc > 1 && !is_dual_accent_word(&bare) {
                                continue;
                            }
                            let hyph = if it.r#ref.contains('-') {
                                Some(strip_acc.replace_all(&it.r#ref, "").into_owned())
                            } else {
                                None
                            };
                            self.add_form(&bare, mks, tag, 1, hyph.as_deref());
                        }
                    }
                } else if !vp_us.is_empty() {
                    let vp_tag = format!("{tag}_VP");
                    for body in vp_us {
                        let c1 = noise_re.replace_all(body, " ");
                        let clean = sug_re.replace_all(&c1, "$2");
                        if clean.matches(US_UDATTA).count() > 5 {
                            let mut consec = 0usize;
                            let mut is_fake = false;
                            for (sm, _) in fast_scan_deva_marks_and_glides(&clean) {
                                if sm.contains(US_UDATTA) {
                                    consec += 1;
                                    if consec > 5 {
                                        is_fake = true;
                                        break;
                                    }
                                } else {
                                    consec = 0;
                                }
                            }
                            if is_fake {
                                continue;
                            }
                        }
                        for m in tok_re.find_iter(&clean) {
                            let tok = m.as_str();
                            if tok.contains('ऽ') || !deva_re().is_match(tok) {
                                continue;
                            }
                            let bare = normalize_lookup_key(tok);
                            if bare.chars().count() < 2 {
                                continue;
                            }
                            let scanned = fast_scan_deva_marks_and_glides(&tok.replace('-', ""));
                            if scanned.is_empty() {
                                continue;
                            }
                            let mks: Vec<String> = scanned
                                .into_iter()
                                .map(|(sm, _)| {
                                    if sm.contains(US_SVARITA) {
                                        "S".to_string()
                                    } else if sm.contains(US_UDATTA) {
                                        "U".to_string()
                                    } else {
                                        String::new()
                                    }
                                })
                                .collect();
                            if mks.iter().filter(|x| !x.is_empty()).count() == 1 {
                                self.add_form(&bare, mks, &vp_tag, 1, None);
                            }
                        }
                    }
                }
            }
        }
    }

    fn ingest_mw_babylon(&mut self, path: &Path) {
        let Ok(raw) = fs::read_to_string(path) else {
            return;
        };
        let deva_acc_re = Regex::new(r"[\u{0900}-\u{0963}\u{0971}-\u{097f}\u{0951}\u{1cd9}—\-]+").unwrap();
        let html_re = Regex::new(r"<[^>]+>").unwrap();
        let num_re = Regex::new(r"^\d+\.\s*").unwrap();
        let see_re = fancy_regex::Regex::new(
            r"^[\u{0900}-\u{097f}\u{0951}\u{1cd9}—\-\(\)\s,]+(?:(?:mf(?:\([^)]*\))?n|mfn|m|f|n|ind)\.?,?\s*)*,\s*see\b(?!\s+above\b)"
        ).unwrap();
        let lead_re = Regex::new(r"^([\u{0900}-\u{0963}\u{0971}-\u{097f}\u{0951}\u{1cd9}—\-]+)").unwrap();
        let paren_re = Regex::new(r"\(([\u{0900}-\u{0963}\u{0971}-\u{097f}]+)\u{0951}[,;\s]").unwrap();
        let or_re = Regex::new(r"\bor\s+([\u{0900}-\u{0963}\u{0971}-\u{097f}\u{0951}\u{1cd9}—\-]+)").unwrap();

        for ent in raw.split("\n\n") {
            if ent.is_empty() || ent.starts_with('#') {
                continue;
            }
            let Some((head, body)) = ent.split_once('\n') else {
                continue;
            };
            if head.is_empty()
                || body.is_empty()
                || head.starts_with('#')
                || (!body.contains('\u{0951}') && !body.contains(US_SVARITA))
            {
                continue;
            }
            let src_tag = if body.contains("ŚBr.") || body.contains("ŚB.") {
                "MW_SB"
            } else {
                "MW"
            };
            let pre_link = body.split("<BR><a ").next().unwrap_or(body);
            let plain = html_re.replace_all(pre_link, " ").trim().to_string();
            let plain_no_num = num_re.replace(&plain, "").into_owned();
            if see_re.is_match(&plain_no_num).unwrap_or(false) {
                continue;
            }
            let head_keys: HashSet<String> = head
                .split('|')
                .map(|h| h.trim())
                .filter(|h| !h.is_empty())
                .map(normalize_lookup_key)
                .collect();
            let lead_tok = lead_re
                .captures(&plain_no_num)
                .map(|c| c[1].to_string())
                .unwrap_or_default();
            if !lead_tok.is_empty() {
                if lead_tok.contains('\u{0951}') || lead_tok.contains(US_SVARITA) {
                    if let Some((k, mks, hyph)) = mw_deva_to_us(&lead_tok) {
                        self.add_stem(&k, mks, src_tag, 1, hyph.as_deref());
                    }
                } else {
                    let prefix_90: String = plain_no_num.chars().take(90).collect();
                    if let Some(caps) = paren_re.captures(&prefix_90) {
                        let pre_acc = &caps[1];
                        let lead_bare = normalize_lookup_key(&lead_tok);
                        if lead_bare.starts_with(pre_acc) {
                            let patched = lead_bare.replacen(pre_acc, &format!("{pre_acc}\u{0951}"), 1);
                            if let Some((k, mks, _)) = mw_deva_to_us(&patched) {
                                let mut hyph = None;
                                if lead_tok.contains('—') || lead_tok.contains('-') {
                                    let ps: Vec<String> = Regex::new(r"[—\-]+")
                                        .unwrap()
                                        .split(&lead_tok)
                                        .filter(|p| !p.is_empty())
                                        .map(sanscript::accent::strip_accents)
                                        .collect();
                                    if ps.len() >= 2 && normalize_lookup_key(&ps.concat()) == k {
                                        hyph = Some(ps.join("-"));
                                    }
                                }
                                self.add_stem(&k, mks, src_tag, 1, hyph.as_deref());
                            }
                        }
                    }
                }
            }
            let prefix_140: String = plain_no_num.chars().take(140).collect();
            for caps in or_re.captures_iter(&prefix_140) {
                let alt = &caps[1];
                if alt.contains('\u{0951}') || alt.contains(US_SVARITA) {
                    if let Some((k, mks, hyph)) = mw_deva_to_us(alt) {
                        if head_keys.contains(&k) {
                            self.add_stem(&k, mks, src_tag, 1, hyph.as_deref());
                        }
                    }
                }
            }
            if !lead_tok.is_empty() {
                let lt_bare = sanscript::accent::strip_accents(&lead_tok);
                if lt_bare.chars().count() <= 4 && lt_bare.ends_with('्') {
                    let prefix_250: String = plain_no_num.chars().take(250).collect();
                    for m in deva_acc_re.find_iter(&prefix_250) {
                        let tok = m.as_str();
                        if (tok.contains('\u{0951}') || tok.contains(US_SVARITA)) && !tok.contains('—') {
                            if let Some((k, mks, _)) = mw_deva_to_us(tok) {
                                if k.chars().count() >= 3 {
                                    self.add_form(&k, mks, src_tag, 1, None);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    fn ingest_iast_dict_babylon(&mut self, path: &Path, tag: &str) {
        let Ok(raw) = fs::read_to_string(path) else {
            return;
        };
        let html_re = Regex::new(r"<[^>]+>").unwrap();
        let lead_re = Regex::new(
            r"^(?:[\u{0900}-\u{097f}˚°\-\s]+)?(?:\d+\.\s*)?([a-zA-Z\u{00c0}-\u{024f}\u{1e00}-\u{1eff}\u{0300}-\u{036f}\-]+)"
        ).unwrap();
        let alt_re = Regex::new(r"\(or\s+[áíúéóā́ī́ū́]\)").unwrap();
        let par_re = Regex::new(r"\(([^)]{3,180})\)").unwrap();
        let vtok_re = Regex::new(r"[a-zA-Z\u{00c0}-\u{024f}\u{1e00}-\u{1eff}\u{0300}-\u{036f}]+").unwrap();

        for ent in raw.split("\n\n") {
            if ent.is_empty() || ent.starts_with('#') {
                continue;
            }
            let Some((head, body)) = ent.split_once('\n') else {
                continue;
            };
            if head.is_empty() || body.is_empty() || head.starts_with('#') {
                continue;
            }
            let pre_link = body.split("<BR><a ").next().unwrap_or(body);
            let plain = html_re.replace_all(pre_link, " ").trim().to_string();
            let p120: String = plain.chars().take(120).collect();
            if !p120.nfd().any(|c| matches!(c, '\u{0301}' | '\u{0300}' | '\u{0302}')) {
                continue;
            }
            if let Some(caps) = lead_re.captures(&plain) {
                let m = caps.get(1).unwrap();
                if let Some((k, mks, hyph)) = iast_accented_to_deva_us(m.as_str(), false) {
                    self.add_stem(&k, mks.clone(), tag, 1, hyph.as_deref());
                    let after: String = plain[m.end()..].chars().take(25).collect();
                    if alt_re.is_match(&after) {
                        let alt_mks: Vec<String> = (0..mks.len())
                            .map(|idx| if idx + 1 == mks.len() { "U".into() } else { String::new() })
                            .collect();
                        self.add_stem(&k, alt_mks, tag, 1, hyph.as_deref());
                    }
                }
            }
            if plain.starts_with('√') {
                if let Some(pc) = par_re.captures(&plain) {
                    for vm in vtok_re.find_iter(&pc[1]) {
                        let vtok = vm.as_str();
                        if vtok.chars().count() >= 3 {
                            if let Some((k, mks, _)) = iast_accented_to_deva_us(vtok, true) {
                                self.add_form(&k, mks, tag, 1, None);
                            }
                        }
                    }
                }
            }
        }
    }

    fn ingest_whitney_roots(&mut self, path: &Path) {
        let Ok(raw) = fs::read_to_string(path) else {
            return;
        };
        let b_re = Regex::new(r"<b>([^<]{2,40})</b>").unwrap();
        for ent in raw.split("\n\n") {
            if ent.is_empty() || ent.starts_with('#') {
                continue;
            }
            let Some((_, body)) = ent.split_once('\n') else {
                continue;
            };
            if body.is_empty() {
                continue;
            }
            for caps in b_re.captures_iter(body) {
                let tok = caps[1].trim();
                if tok.contains('-') || tok.contains(' ') {
                    continue;
                }
                if let Some((k, mks, _)) = iast_accented_to_deva_us(tok, true) {
                    self.add_form(&k, mks, "Whitney", 1, None);
                }
            }
        }
    }

    pub fn lookup_form(&self, word_deva: &str) -> AccentSourceMap {
        let key = normalize_lookup_key(word_deva);
        if let Some(res) = self.form_accents.get(&key) {
            return res.clone();
        }
        let alt = kanva_orth_alias(&key);
        if alt != key {
            self.form_accents.get(&alt).cloned().unwrap_or_default()
        } else {
            HashMap::new()
        }
    }

    pub fn lookup_stem(&self, stem_deva: &str) -> AccentSourceMap {
        let key = normalize_lookup_key(stem_deva);
        if let Some(res) = self.stem_accents.get(&key) {
            return res.clone();
        }
        let alt = kanva_orth_alias(&key);
        if alt != key {
            self.stem_accents.get(&alt).cloned().unwrap_or_default()
        } else {
            HashMap::new()
        }
    }

    pub fn get_canonical_hyphenation(&self, word_deva: &str) -> Option<String> {
        let key = normalize_lookup_key(word_deva);
        if let Some(h) = self.form_hyphens.get(&key) {
            return Some(h.clone());
        }
        let alt = kanva_orth_alias(&key);
        if alt != key {
            self.form_hyphens.get(&alt).cloned()
        } else {
            None
        }
    }

    pub fn analyze_morph(&mut self, word_deva: &str) -> MorphInfo {
        let key = normalize_lookup_key(word_deva);
        if let Some(cached) = self.morph_cache.get(&key) {
            return cached.clone();
        }
        let acc_re = Regex::new(r"[\u{0951}-\u{0957}\u{1cd0}-\u{1cf4}\u{1cf7}-\u{1cff}]").unwrap();
        let mut clean_d = join_virama_vowels(
            acc_re
                .replace_all(word_deva, "")
                .replace('-', "")
                .replace('ऽ', "")
                .trim(),
        );
        if clean_d.ends_with('ं') && clean_d.chars().count() >= 2 {
            clean_d.pop();
            clean_d.push_str("म्");
        }
        let mut slp = deva_to_slp(&clean_d);
        let mut ents = kosha_get_slp(&slp);
        if ents.is_empty() && slp.contains('M') {
            let slp_ps = slp_anusvara_to_homorganic(&slp);
            if slp_ps != slp {
                let ents_ps = kosha_get_slp(&slp_ps);
                if !ents_ps.is_empty() {
                    ents = ents_ps;
                    slp = slp_ps;
                }
            }
        }
        let mut info = MorphInfo {
            slp: slp.clone(),
            ..Default::default()
        };
        let mut seen_stems = HashSet::new();
        for e in ents {
            match e {
                PadaEntry::Tinanta(t) => {
                    info.is_tinanta = true;
                    let d = t.dhatu();
                    info.tin_entries.push(TinInfo {
                        prefixes: d.prefixes().to_vec(),
                        clean_text: t.dhatu_text().to_string(),
                        gana: match d {
                            vidyut_prakriya::args::Dhatu::Mula(m) => format!("{:?}", m.gana()),
                            vidyut_prakriya::args::Dhatu::Nama(_) => "Nama".to_string(),
                        },
                        sanadi: d.sanadi().iter().map(|s| s.as_str().to_string()).collect(),
                        prayoga: t.prayoga().as_str().to_string(),
                        lakara: t.lakara().aupadeshika().to_string(),
                        purusha: match t.purusha() {
                            vidyut_prakriya::args::Purusha::Prathama => "praTama",
                            vidyut_prakriya::args::Purusha::Madhyama => "maDyama",
                            vidyut_prakriya::args::Purusha::Uttama => "uttama",
                        }
                        .to_string(),
                        vacana: t.vacana().as_str().to_string(),
                    });
                }
                PadaEntry::Subanta(s) => {
                    info.is_subanta = true;
                    let is_voc = s.vibhakti() == vidyut_prakriya::args::Vibhakti::Sambodhana;
                    if is_voc {
                        info.voc_possible = true;
                    } else {
                        info.has_non_voc_subanta = true;
                    }
                    if s.linga() == vidyut_prakriya::args::Linga::Stri
                        && s.vibhakti() == vidyut_prakriya::args::Vibhakti::Prathama
                        && s.vacana() == vidyut_prakriya::args::Vacana::Eka
                    {
                        info.is_stri_prathama_eka = true;
                    }
                    let lemma = s.pratipadika_entry().lemma().to_string();
                    match s.pratipadika_entry() {
                        PratipadikaEntry::Krdanta(k) => {
                            info.is_krdanta = true;
                            let d = k.dhatu();
                            info.krt_entries.push(KrtInfo {
                                prefixes: d.prefixes().to_vec(),
                                clean_text: k.dhatu_text().to_string(),
                                gana: match d {
                                    vidyut_prakriya::args::Dhatu::Mula(m) => format!("{:?}", m.gana()),
                                    vidyut_prakriya::args::Dhatu::Nama(_) => "Nama".to_string(),
                                },
                                sanadi: d.sanadi().iter().map(|sa| sa.as_str().to_string()).collect(),
                                krt: k.krt().as_str().to_string(),
                                prayoga: k.prayoga().map(|p| p.as_str().to_string()).unwrap_or_default(),
                                lakara: k.lakara().map(|l| l.aupadeshika().to_string()).unwrap_or_default(),
                                vibhakti: s.vibhakti().as_str().to_string(),
                            });
                        }
                        PratipadikaEntry::Basic(_) => {
                            info.has_non_krt_subanta = true;
                        }
                    }
                    if !lemma.is_empty() && seen_stems.insert(lemma.clone()) {
                        info.sub_stems.push(lemma);
                    }
                }
                PadaEntry::Avyaya(s) => {
                    info.is_avyaya = true;
                    info.is_subanta = true;
                    let is_voc = s.vibhakti() == vidyut_prakriya::args::Vibhakti::Sambodhana;
                    if is_voc {
                        info.voc_possible = true;
                    } else {
                        info.has_non_voc_subanta = true;
                    }
                    let lemma = s.pratipadika_entry().lemma().to_string();
                    match s.pratipadika_entry() {
                        PratipadikaEntry::Krdanta(k) => {
                            info.is_krdanta = true;
                            let d = k.dhatu();
                            info.krt_entries.push(KrtInfo {
                                prefixes: d.prefixes().to_vec(),
                                clean_text: k.dhatu_text().to_string(),
                                gana: match d {
                                    vidyut_prakriya::args::Dhatu::Mula(m) => format!("{:?}", m.gana()),
                                    vidyut_prakriya::args::Dhatu::Nama(_) => "Nama".to_string(),
                                },
                                sanadi: d.sanadi().iter().map(|sa| sa.as_str().to_string()).collect(),
                                krt: k.krt().as_str().to_string(),
                                prayoga: k.prayoga().map(|p| p.as_str().to_string()).unwrap_or_default(),
                                lakara: k.lakara().map(|l| l.aupadeshika().to_string()).unwrap_or_default(),
                                vibhakti: s.vibhakti().as_str().to_string(),
                            });
                        }
                        PratipadikaEntry::Basic(_) => {
                            info.has_non_krt_subanta = true;
                        }
                    }
                    if !lemma.is_empty() && seen_stems.insert(lemma.clone()) {
                        info.sub_stems.push(lemma);
                    }
                }
                PadaEntry::Unknown => {}
            }
        }
        self.morph_cache.insert(key, info.clone());
        info
    }

    pub fn project_stem_accents(
        &mut self,
        word_deva: &str,
    ) -> Vec<(Vec<String>, String, Option<String>)> {
        let key = normalize_lookup_key(word_deva);
        let n_w = fast_syllable_count(&key);
        if n_w == 0 {
            return Vec::new();
        }
        let morph = self.analyze_morph(&key);
        let slp = &morph.slp;
        let mut cand_stems_slp = morph.sub_stems.clone();
        let l_slp = slp.len();
        for (t_len, tail_map) in declension_tails_by_len() {
            if l_slp >= *t_len + 2 {
                if let Some(fins) = tail_map.get(&slp[l_slp - t_len..]) {
                    let pre = &slp[..l_slp - t_len];
                    for fin in fins {
                        let st = format!("{pre}{fin}");
                        if !cand_stems_slp.contains(&st) {
                            cand_stems_slp.push(st);
                        }
                    }
                }
            }
        }
        if !cand_stems_slp.contains(slp) {
            cand_stems_slp.push(slp.clone());
        }

        let mut results: HashMap<Vec<String>, (HashSet<String>, Option<String>)> = HashMap::new();
        let blocked_61182 = ["go", "Svan", "rAj", "rAjan", "kruYc", "yad", "tad", "kim", "etad"];

        for st_slp in cand_stems_slp {
            let st_key = normalize_lookup_key(&slp_to_deva(&st_slp));
            let Some(hits) = self.stem_accents.get(&st_key) else {
                continue;
            };
            let n_st = fast_syllable_count(&st_key);
            if n_st == 0 || n_st > n_w + 1 {
                continue;
            }
            let st_hyph = self.stem_hyphens.get(&st_key);
            let mut word_hyph: Option<String> = None;
            if let Some(sh) = st_hyph {
                if let Some((p0, _)) = sh.split_once('-') {
                    if key.starts_with(p0) && key.len() > p0.len() {
                        let cand_h = format!("{p0}-{}", &key[p0.len()..]);
                        if is_valid_compound_hyphenation(&cand_h, &key) {
                            word_hyph = Some(cand_h);
                        }
                    }
                }
            }
            for (st_marks, srcs) in hits {
                let acc_pos: Vec<(usize, &str)> = st_marks
                    .iter()
                    .enumerate()
                    .filter(|(_, m)| !m.is_empty())
                    .map(|(i, m)| (i, m.as_str()))
                    .collect();
                if acc_pos.len() != 1 {
                    continue;
                }
                let (acc_idx, acc_mk) = acc_pos[0];
                if acc_idx < n_w {
                    let eff_mk = if acc_mk == "S" && !syllable_has_jatya_glide(&key, acc_idx) {
                        "U"
                    } else {
                        acc_mk
                    };
                    let proj: Vec<String> = (0..n_w)
                        .map(|i| if i == acc_idx { eff_mk.to_string() } else { String::new() })
                        .collect();
                    let entry = results
                        .entry(proj)
                        .or_insert_with(|| (HashSet::new(), word_hyph.clone()));
                    for s in srcs.keys() {
                        entry.0.insert(s.clone());
                    }
                    if word_hyph.is_some() && entry.1.is_none() {
                        entry.1 = word_hyph.clone();
                    }
                }
                let last_st_c = st_slp.chars().last().unwrap_or('a');
                if acc_idx + 1 == n_st
                    && n_w > n_st
                    && (!matches!(last_st_c, 'a' | 'A') || n_st == 1)
                    && !blocked_61182.contains(&st_slp.as_str())
                    && !st_slp.ends_with("aYc")
                    && !st_slp.ends_with("ac")
                    && !st_slp.ends_with("rAj")
                    && !(slp.ends_with("am") || slp.ends_with('O'))
                {
                    let proj_end: Vec<String> = (0..n_w)
                        .map(|i| if i + 1 == n_w { "U".to_string() } else { String::new() })
                        .collect();
                    let entry = results
                        .entry(proj_end)
                        .or_insert_with(|| (HashSet::new(), word_hyph.clone()));
                    for s in srcs.keys() {
                        entry.0.insert(s.clone());
                    }
                }
            }
        }

        results
            .into_iter()
            .map(|(mks, (srcs, hyph))| {
                let mut tags = Vec::new();
                if srcs.contains("MW_SB") {
                    tags.push("*MW* ŚBr.".to_string());
                } else if srcs.contains("MW") {
                    tags.push("*MW*".to_string());
                }
                if srcs.contains("Macdonell") {
                    tags.push("*Macdonell*".to_string());
                }
                if srcs.contains("Lanman") {
                    tags.push("*Lanman*".to_string());
                }
                (mks, tags.join(", "), hyph)
            })
            .collect()
    }

    fn ensure_slp_stems(&mut self) {
        if self.slp_stems.is_empty() && !self.stem_accents.is_empty() {
            self.slp_stems = self
                .stem_accents
                .keys()
                .map(|k| deva_to_slp(k))
                .collect();
        }
    }

    fn matches_stem_slp_fast(&mut self, slp_w: &str) -> bool {
        self.ensure_slp_stems();
        if self.slp_stems.contains(slp_w) {
            return true;
        }
        let l_slp = slp_w.len();
        for (t_len, tail_map) in declension_tails_by_len() {
            if l_slp >= *t_len + 2 {
                if let Some(fins) = tail_map.get(&slp_w[l_slp - t_len..]) {
                    let pre = &slp_w[..l_slp - t_len];
                    for fin in fins {
                        if self.slp_stems.contains(&format!("{pre}{fin}")) {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    pub fn word_score_slp(&mut self, slp_w: &str) -> i64 {
        if slp_w.is_empty() {
            return 0;
        }
        if let Some(&c) = self.word_score_cache.get(slp_w) {
            return c;
        }
        if never_single_pada_slp().contains(slp_w) {
            self.word_score_cache.insert(slp_w.to_string(), 0);
            return 0;
        }
        if sb_function_words_slp().contains(slp_w) {
            self.word_score_cache.insert(slp_w.to_string(), 1000);
            return 1000;
        }
        let mut sc = self.slp_vocab.get(slp_w).copied().unwrap_or(0);
        if sc <= 0 {
            let slp_m = slp_homorganic_to_anusvara(slp_w);
            if slp_m != slp_w {
                sc = self.slp_vocab.get(&slp_m).copied().unwrap_or(0);
            }
        }
        if sc <= 0 && (slp_w.contains('L') || slp_w.contains("mv")) {
            let slp_alt = slp_w.replace("mv", "Mv").replace("Lh", "D").replace('L', "q");
            sc = self.slp_vocab.get(&slp_alt).copied().unwrap_or(0);
        }
        if sc > 0 {
            let res = if slp_w.len() <= 2 && sc < 5 { 0 } else { sc + 25 };
            self.word_score_cache.insert(slp_w.to_string(), res);
            return res;
        }
        if slp_w.len() <= 2 {
            self.word_score_cache.insert(slp_w.to_string(), 0);
            return 0;
        }
        if FUSED_PREFIX_BLOCK_SLP
            .iter()
            .any(|pf| slp_w.starts_with(pf) && slp_w.len() >= pf.len() + 3)
        {
            self.word_score_cache.insert(slp_w.to_string(), 0);
            return 0;
        }
        if !kosha_get_slp(slp_w).is_empty()
            || (slp_w.contains('M') && !kosha_get_slp(&slp_anusvara_to_homorganic(slp_w)).is_empty())
        {
            self.word_score_cache.insert(slp_w.to_string(), 8);
            return 8;
        }
        if self.matches_stem_slp_fast(slp_w) {
            self.word_score_cache.insert(slp_w.to_string(), 12);
            return 12;
        }
        if ["antar", "tiras", "puras", "prAdur", "Avir", "punar"]
            .iter()
            .any(|p| slp_w.starts_with(p))
            && ["DAya", "hftya", "kftya", "gatya", "etya", "dAya", "sTAya", "nIya", "BUya", "Srutya"]
                .iter()
                .any(|s| slp_w.ends_with(s))
        {
            self.word_score_cache.insert(slp_w.to_string(), 40);
            return 40;
        }
        if word_count_slp1(slp_w) >= 4 {
            self.word_score_cache.insert(slp_w.to_string(), 6);
            return 6;
        }
        self.word_score_cache.insert(slp_w.to_string(), 0);
        0
    }
}
