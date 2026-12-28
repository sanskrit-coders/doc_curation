//! Shared `vidyut_kosha::Kosha` loader and cached morphology predicates.

use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use vidyut_kosha::entries::{PadaEntry, PratipadikaEntry};
use vidyut_kosha::Kosha;
use vidyut_prakriya::args::{Dhatu, Krt, Lakara, Purusha, Vacana};

use super::padapatha_fixer::{safe_anvadesha_2432, safe_enclitic_8118};
use super::reconciler::has_us_accents;
use super::sandhi_check::{devanagari_to_slp1, slp1_to_devanagari};
use super::validator::upasarga_prefixes;

pub const DEFAULT_VIDYUT_KOSHA: &str =
    "/home/vvasuki/gitland/ambuda-org/vidyut/vidyut-data/data/build/vidyut-latest/kosha";

static KOSHA_SINGLETON: OnceLock<Option<Kosha>> = OnceLock::new();

pub fn get_vidyut_kosha() -> Option<&'static Kosha> {
    KOSHA_SINGLETON
        .get_or_init(|| {
            let path = std::env::var("VIDYUT_KOSHA_DIR")
                .ok()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| DEFAULT_VIDYUT_KOSHA.to_string());
            let p = Path::new(&path);
            if !p.is_dir() {
                return None;
            }
            Kosha::new(p).ok()
        })
        .as_ref()
}

pub fn vidyut_kosha_available() -> bool {
    get_vidyut_kosha().is_some()
}

pub fn kosha_get_slp(slp_word: &str) -> Vec<PadaEntry<'static>> {
    let Some(kosha) = get_vidyut_kosha() else {
        return Vec::new();
    };
    if slp_word.is_empty() {
        return Vec::new();
    }
    let mut res = kosha.get_all(slp_word);
    if res.is_empty() && slp_word.ends_with('H') {
        let stem = &slp_word[..slp_word.len() - 1];
        res = kosha.get_all(&format!("{stem}s"));
        if res.is_empty() {
            res = kosha.get_all(&format!("{stem}r"));
        }
    }
    if res.is_empty() && slp_word.ends_with('M') {
        let stem = &slp_word[..slp_word.len() - 1];
        res = kosha.get_all(&format!("{stem}m"));
    }
    if res.is_empty() && slp_word.ends_with('d') {
        let stem = &slp_word[..slp_word.len() - 1];
        res = kosha.get_all(&format!("{stem}t"));
    }
    if res.is_empty() && slp_word.ends_with('q') {
        let stem = &slp_word[..slp_word.len() - 1];
        res = kosha.get_all(&format!("{stem}w"));
    }
    res
}

pub fn restore_homorganic_nasals_slp(slp_w: &str) -> String {
    let bytes = slp_w.as_bytes();
    let mut out = String::with_capacity(slp_w.len());
    for (i, ch) in slp_w.chars().enumerate() {
        if ch == 'M' {
            if let Some(&nb) = bytes.get(i + 1) {
                let nc = nb as char;
                let rep = if "kKgGN".contains(nc) {
                    'N'
                } else if "cCjJY".contains(nc) {
                    'Y'
                } else if "wWqQR".contains(nc) {
                    'R'
                } else if "tTdDn".contains(nc) {
                    'n'
                } else if "pPbBm".contains(nc) {
                    'm'
                } else {
                    'M'
                };
                out.push(rep);
                continue;
            }
        }
        out.push(ch);
    }
    out
}

pub fn kosha_get_deva(bare_deva: &str) -> Vec<PadaEntry<'static>> {
    if bare_deva.is_empty() {
        return Vec::new();
    }
    let slp = devanagari_to_slp1(bare_deva);
    let mut ents = kosha_get_slp(&slp);
    let hom = restore_homorganic_nasals_slp(&slp);
    if hom != slp {
        let mut seen = HashSet::new();
        for e in &ents {
            seen.insert(format!("{e:?}"));
        }
        for e in kosha_get_slp(&hom) {
            if seen.insert(format!("{e:?}")) {
                ents.push(e);
            }
        }
    }
    ents
}

pub fn dhatu_has_prefixes(d: &Dhatu) -> bool {
    !d.prefixes().is_empty()
}

pub fn is_vidyut_simplex_tinanta(bare: &str) -> bool {
    if bare.is_empty() || bare.contains('-') || bare == "अविशताम्" {
        return false;
    }
    static CACHE: OnceLock<Mutex<HashMap<String, bool>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(&v) = cache.lock().unwrap().get(bare) {
        return v;
    }
    let slp = devanagari_to_slp1(bare);
    let mut ans = false;
    for ent in kosha_get_slp(&slp) {
        if let PadaEntry::Tinanta(t) = ent {
            if !dhatu_has_prefixes(t.dhatu()) {
                ans = true;
                break;
            }
        }
    }
    let mut guard = cache.lock().unwrap();
    if guard.len() > 8192 {
        guard.clear();
    }
    guard.insert(bare.to_string(), ans);
    ans
}

pub fn is_unambiguous_vidyut_tinanta(bare: &str) -> bool {
    if bare.is_empty()
        || bare.contains('-')
        || safe_enclitic_8118().contains(bare)
        || safe_anvadesha_2432().contains(bare)
    {
        return false;
    }
    if get_vidyut_kosha().is_none() {
        return false;
    }
    static CACHE: OnceLock<Mutex<HashMap<String, bool>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(&v) = cache.lock().unwrap().get(bare) {
        return v;
    }

    let mut cands = vec![bare.to_string()];
    if bare.contains('छ') && !bare.contains("च्छ") {
        let gem = fancy_regex::Regex::new(r"(?<!च्)छ")
            .unwrap()
            .replace_all(bare, "च्छ")
            .into_owned();
        if gem != bare {
            cands.push(gem);
        }
    }

    let mut ans = false;
    for cand in &cands {
        let slp = devanagari_to_slp1(cand);
        let ents = kosha_get_slp(&slp);
        if ents.is_empty() {
            continue;
        }
        let simplex_tins: Vec<_> = ents
            .iter()
            .filter_map(|e| match e {
                PadaEntry::Tinanta(t) if !dhatu_has_prefixes(t.dhatu()) => Some(t),
                _ => None,
            })
            .collect();
        if simplex_tins.is_empty() {
            continue;
        }
        let is_lot_tu = (cand.ends_with("तु") || cand.ends_with("न्तु"))
            && simplex_tins.iter().any(|t| t.lakara() == Lakara::Lot);
        let is_lat_ti = (cand.ends_with("ति") || cand.ends_with("न्ति"))
            && simplex_tins.iter().any(|t| t.lakara() == Lakara::Lat);

        let mut ok = true;
        for e in &ents {
            match e {
                PadaEntry::Tinanta(_) => continue,
                PadaEntry::Subanta(s) => match s.pratipadika_entry() {
                    PratipadikaEntry::Basic(b)
                        if is_lot_tu && b.pratipadika().text() == slp =>
                    {
                        continue
                    }
                    PratipadikaEntry::Krdanta(k)
                        if is_lat_ti && matches!(k.krt(), Krt::Base(vidyut_prakriya::args::BaseKrt::Satf)) =>
                    {
                        continue
                    }
                    _ => {
                        ok = false;
                        break;
                    }
                },
                _ => {
                    ok = false;
                    break;
                }
            }
        }
        if ok {
            ans = true;
            break;
        }
    }

    let mut guard = cache.lock().unwrap();
    if guard.len() > 8192 {
        guard.clear();
    }
    guard.insert(bare.to_string(), ans);
    ans
}

pub fn nominal_tin_homograph_check(
    bare_w: &str,
    ref_w: &str,
    prov: &str,
    prev_bare: &str,
) -> bool {
    if has_us_accents(ref_w)
        || ref_w.contains('-')
        || !(bare_w.ends_with("ताम्") || bare_w.ends_with("तः") || bare_w.ends_with("ये"))
    {
        return false;
    }
    let verb_explicit_re =
        Regex::new(r"(?:√|लट्|लोट्|लिङ्|लङ्|लुङ्|लिट्|लेट्|लृट्|लृङ्|आशीर्लिङ्)").unwrap();
    let pos_corpus_re = fancy_regex::Regex::new(
        r"\*(?:RV|TS|TB|TK|AV|SB-M|SB-K|VS-M|VS-K|VS|KS|MS|Whitney|Lanman)\*-(?!0(?:/|,|\)))[1-9]",
    )
    .unwrap();
    let zero_slash_pos_re = Regex::new(r"\*[A-Z-]+\*-0/[1-9]").unwrap();
    if verb_explicit_re.is_match(prov) || pos_corpus_re.is_match(prov).unwrap_or(false) {
        return false;
    }

    let slp = devanagari_to_slp1(bare_w);
    let ents = kosha_get_slp(&slp);
    let subs: Vec<_> = ents
        .iter()
        .filter_map(|e| match e {
            PadaEntry::Subanta(s) => Some(s),
            _ => None,
        })
        .collect();
    let tins: Vec<_> = ents
        .iter()
        .filter_map(|e| match e {
            PadaEntry::Tinanta(t) => Some(t),
            _ => None,
        })
        .collect();
    if subs.is_empty() || tins.is_empty() {
        return false;
    }
    if upasarga_prefixes().contains(&prev_bare)
        && bare_w.starts_with('अ')
        && tins
            .iter()
            .any(|t| matches!(t.lakara(), Lakara::Lan | Lakara::Lun))
    {
        return false;
    }
    let has_non_krt = subs
        .iter()
        .any(|s| !matches!(s.pratipadika_entry(), PratipadikaEntry::Krdanta(_)));
    if !(has_non_krt || zero_slash_pos_re.is_match(prov)) {
        return false;
    }
    for t in tins {
        if dhatu_has_prefixes(t.dhatu()) {
            return false;
        }
        let lak = t.lakara();
        let pur = t.purusha();
        let vac = t.vacana();
        let ok = (matches!(pur, Purusha::Prathama | Purusha::Madhyama) && vac == Vacana::Dvi)
            || lak == Lakara::Lut
            || (bare_w.ends_with("ताम्")
                && lak == Lakara::Lot
                && pur == Purusha::Prathama
                && matches!(vac, Vacana::Eka | Vacana::Dvi))
            || (bare_w.ends_with("ये") && pur == Purusha::Uttama && vac == Vacana::Eka);
        if !ok {
            return false;
        }
    }
    true
}

pub fn kosha_stems_deva(bare_deva: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for ent in kosha_get_deva(bare_deva) {
        if let PadaEntry::Subanta(s) = ent {
            if let PratipadikaEntry::Basic(b) = s.pratipadika_entry() {
                let st_deva = slp1_to_devanagari(b.pratipadika().text());
                if !st_deva.is_empty() && seen.insert(st_deva.clone()) {
                    out.push(st_deva);
                }
            }
        }
    }
    out
}

pub fn kosha_all_stems_deva(bare_deva: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for ent in kosha_get_deva(bare_deva) {
        let st_deva = match ent {
            PadaEntry::Subanta(s) => slp1_to_devanagari(s.pratipadika_entry().lemma()),
            _ => continue,
        };
        if !st_deva.is_empty() && seen.insert(st_deva.clone()) {
            out.push(st_deva);
        }
    }
    out
}

#[derive(Clone, Debug, Default)]
pub struct KoshaSubantaSummary {
    pub krt_list: Vec<(String, String, String, String)>, // (dhatu_slp, krt_name, stem_deva, vibhakti_debug)
    pub can_be_voc: bool,
    pub only_voc: bool,
    pub is_neuter_only: bool,
    pub has_juhotyadi_satr: bool,
}

const SPURIOUS_KOSHA_DHATUS: &[&str] = &[
    "stomi", "karti", "devi", "Iqi", "agni", "somi", "homi", "devI", "pati",
    "mati", "gati", "ravi", "kavi", "mani", "hari", "muni", "rAti",
];

pub fn kosha_subanta_info_full(bare_deva: &str) -> KoshaSubantaSummary {
    let mut out = KoshaSubantaSummary::default();
    let mut has_voc = false;
    let mut has_non_voc = false;
    let mut lingas: Vec<String> = Vec::new();

    for ent in kosha_get_deva(bare_deva) {
        if let PadaEntry::Subanta(s) = ent {
            let vib = format!("{:?}", s.vibhakti());
            let lin = format!("{:?}", s.linga());
            if !lin.is_empty() {
                lingas.push(lin);
            }
            if vib.contains("Sambodhana") {
                has_voc = true;
            } else {
                has_non_voc = true;
            }
            if let PratipadikaEntry::Krdanta(k) = s.pratipadika_entry() {
                let dh_slp = k.dhatu_entry().clean_text().to_string();
                let krt_name = format!("{:?}", k.krt());
                let krt_short = krt_name
                    .trim_start_matches("Base(")
                    .trim_start_matches("Unadi(")
                    .trim_end_matches(')')
                    .to_string();
                if krt_short.contains("Satf") {
                    if let Dhatu::Mula(m) = k.dhatu_entry().dhatu() {
                        if format!("{:?}", m.gana()).contains("Juhotyadi") {
                            out.has_juhotyadi_satr = true;
                        }
                    }
                }
                if SPURIOUS_KOSHA_DHATUS.contains(&dh_slp.as_str()) {
                    continue;
                }
                let st_deva = match s.pratipadika_entry() {
                    PratipadikaEntry::Basic(b) => slp1_to_devanagari(b.pratipadika().text()),
                    // vidyut_kosha's KrdantaEntry::lemma() returns dhatu_text() (e.g. "यज्"),
                    // not the derived pratipadika stem (e.g. "यज्ञ").
                    PratipadikaEntry::Krdanta(_) => String::new(),
                };
                out.krt_list.push((dh_slp, krt_short, st_deva, vib));
            }
        }
    }
    out.can_be_voc = has_voc;
    out.only_voc = has_voc && !has_non_voc;
    out.is_neuter_only = !lingas.is_empty() && lingas.iter().all(|l| l.contains("Napumsaka"));
    out
}
