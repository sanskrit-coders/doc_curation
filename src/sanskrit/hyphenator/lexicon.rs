//! Port of `doc_curation.sanskrit.hyphenator.lexicon` backed by `fst::Map`.

use fst::{Map, MapBuilder};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use walkdir::WalkDir;

pub const MERGER_EXPS_SLP: &[(&str, &[(&str, &str)])] = &[
    ("A", &[("a", "a"), ("a", "A"), ("A", "a"), ("A", "A")]),
    ("I", &[("i", "i"), ("i", "I"), ("I", "i"), ("I", "I")]),
    ("U", &[("u", "u"), ("u", "U"), ("U", "u"), ("U", "U")]),
    ("F", &[("f", "f")]),
    ("e", &[("a", "i"), ("a", "I"), ("A", "i"), ("A", "I")]),
    ("o", &[("a", "u"), ("a", "U"), ("A", "u"), ("A", "U")]),
    ("E", &[("a", "e"), ("a", "E"), ("A", "e"), ("A", "E")]),
    ("O", &[("a", "o"), ("a", "O"), ("A", "o"), ("A", "O")]),
];

pub fn merger_exps(ch: char) -> Option<&'static [(&'static str, &'static str)]> {
    match ch {
        'A' => Some(&[("a", "a"), ("a", "A"), ("A", "a"), ("A", "A")]),
        'I' => Some(&[("i", "i"), ("i", "I"), ("I", "i"), ("I", "I")]),
        'U' => Some(&[("u", "u"), ("u", "U"), ("U", "u"), ("U", "U")]),
        'F' => Some(&[("f", "f")]),
        'e' => Some(&[("a", "i"), ("a", "I"), ("A", "i"), ("A", "I")]),
        'o' => Some(&[("a", "u"), ("a", "U"), ("A", "u"), ("A", "U")]),
        'E' => Some(&[("a", "e"), ("a", "E"), ("A", "e"), ("A", "E")]),
        'O' => Some(&[("a", "o"), ("a", "O"), ("A", "o"), ("A", "O")]),
        _ => None,
    }
}

pub const VOWELS_SLP: &str = "aAiIuUfFxXeEoO";

pub fn is_vowel_slp(ch: char) -> bool {
    matches!(
        ch,
        'a' | 'A' | 'i' | 'I' | 'u' | 'U' | 'f' | 'F' | 'x' | 'X' | 'e' | 'E' | 'o' | 'O'
    )
}

pub const INFLECTED_TAIL_FINALS: &[(&str, &[&str])] = &[
    ("tvena", &["a", "A", "i", "I", "u", "U", "f", "t", "n", "s", ""]),
    ("tvam", &["a", "A", "i", "I", "u", "U", "f", "t", "n", "s", ""]),
    ("tvaM", &["a", "A", "i", "I", "u", "U", "f", "t", "n", "s", ""]),
    ("tvAt", &["a", "A", "i", "I", "u", "U", "f", "t", "n", "s", ""]),
    ("tvAd", &["a", "A", "i", "I", "u", "U", "f", "t", "n", "s", ""]),
    ("tva", &["a", "A", "i", "I", "u", "U", "f", "t", "n", "s", ""]),
    ("tAyAH", &["a", "A", "i", "I", "u", "U", "f", "t", "n", "s", ""]),
    ("tAyE", &["a", "A", "i", "I", "u", "U", "f", "t", "n", "s", ""]),
    ("tAsu", &["a", "A", "i", "I", "u", "U", "f", "t", "n", "s", ""]),
    ("tAm", &["a", "A", "i", "I", "u", "U", "f", "t", "n", "s", ""]),
    ("tAM", &["a", "A", "i", "I", "u", "U", "f", "t", "n", "s", ""]),
    ("tA", &["a", "A", "i", "I", "u", "U", "f", "t", "n", "s", ""]),
    ("eByaH", &["a", ""]),
    ("ByaH", &["a", "A", "i", "I", "u", "U", "t", "n", "s", ""]),
    ("ByAm", &["a", "A", "i", "I", "u", "U", "n", ""]),
    ("IBiH", &["i", "I", ""]),
    ("AnAm", &["a", "A", ""]),
    ("ARAm", &["a", "A", ""]),
    ("AbhiH", &["A", "a", ""]),
    ("ABiH", &["A", "a", ""]),
    ("iBiH", &["i", "I", ""]),
    ("InAm", &["i", "I", ""]),
    ("uBiH", &["u", "U", ""]),
    ("UnAm", &["u", "U", ""]),
    ("AyAH", &["A", "a", ""]),
    ("AyAm", &["A", "a", ""]),
    ("AyAM", &["A", "a", ""]),
    ("AyE", &["A", "a", ""]),
    ("Ani", &["a", ""]),
    ("ARi", &["a", ""]),
    ("Ini", &["i", "I", ""]),
    ("Uni", &["u", "U", ""]),
    ("FRi", &["f", ""]),
    ("asya", &["a", "t", "n", "s", ""]),
    ("ayaH", &["i", "I", ""]),
    ("avaH", &["u", "U", ""]),
    ("ena", &["a", ""]),
    ("eRa", &["a", ""]),
    ("Aya", &["a", ""]),
    ("ayA", &["A", "a", ""]),
    ("Asu", &["A", "a", ""]),
    ("inA", &["i", "I", ""]),
    ("aye", &["i", "I", ""]),
    ("unA", &["u", "U", ""]),
    ("ave", &["u", "U", ""]),
    ("At", &["a", "t", "n", "s", ""]),
    ("Ad", &["a", "t", "n", "s", ""]),
    ("am", &["a", "t", "n", "s", ""]),
    ("aM", &["a", "t", "n", "s", ""]),
    ("aH", &["a", "A", "t", "n", "s", ""]),
    ("An", &["a", ""]),
    ("EH", &["a", ""]),
    ("ezu", &["a", ""]),
    ("Am", &["A", "a", ""]),
    ("AM", &["A", "a", ""]),
    ("AH", &["a", "A", "as", ""]),
    ("iH", &["i", "I", "is", ""]),
    ("IH", &["i", "I", ""]),
    ("im", &["i", "I", ""]),
    ("iM", &["i", "I", ""]),
    ("Im", &["i", "I", ""]),
    ("IM", &["i", "I", ""]),
    ("eH", &["i", "I", ""]),
    ("In", &["i", "I", ""]),
    ("uH", &["u", "U", "us", ""]),
    ("um", &["u", "U", ""]),
    ("uM", &["u", "U", ""]),
    ("Um", &["u", "U", ""]),
    ("UM", &["u", "U", ""]),
    ("oH", &["u", "U", ""]),
    ("Un", &["u", "U", ""]),
    ("fH", &["f", ""]),
    ("fn", &["f", ""]),
    ("yaH", &["a", "A", "i", "I", "u", "U", "f", ""]),
    ("yoH", &["a", "A", "i", "I", "u", "U", "f", ""]),
    ("yAH", &["i", "I", ""]),
    ("yE", &["i", "I", ""]),
    ("yAm", &["i", "I", ""]),
    ("yAM", &["i", "I", ""]),
    ("yA", &["i", "I", ""]),
    ("e", &["a", "A", "t", "n", "s", ""]),
    ("O", &["a", "i", "u", "t", "n", "s", ""]),
    ("A", &["a", "A", "i", "I", "u", "U", "f", "t", "n", "s", ""]),
];

pub fn slp1_to_hk(slp: &str) -> String {
    let mut out = String::new();
    for ch in slp.chars() {
        let s = match ch {
            'K' => "kh",
            'G' => "gh",
            'N' => "G",
            'C' => "ch",
            'J' => "jh",
            'Y' => "J",
            'w' => "T",
            'W' => "Th",
            'q' => "D",
            'Q' => "Dh",
            'R' => "N",
            'T' => "th",
            'D' => "dh",
            'P' => "ph",
            'B' => "bh",
            'S' => "z",
            'z' => "S",
            'f' => "R",
            'F' => "RR",
            'x' => "lR",
            'X' => "lRR",
            'E' => "ai",
            'O' => "au",
            'Z' => "'",
            _ => {
                out.push(ch);
                continue;
            }
        };
        out.push_str(s);
    }
    out
}

pub fn data_dir() -> PathBuf {
    let manifest_cand = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("doc_curation/llm/proofreader/data/vocabulary");
    if manifest_cand.is_dir() {
        return manifest_cand;
    }
    PathBuf::from("doc_curation/llm/proofreader/data/vocabulary")
}

#[derive(Clone, Debug, Default)]
pub struct ClosedSets {
    pub upasargas: HashSet<String>,
    pub pronouns: HashSet<String>,
    pub particles: HashSet<String>,
    pub all: HashSet<String>,
}

pub trait HyphenLexicon {
    fn word_count_slp1(&self, slp_w: &str) -> i64;
    fn is_valid_member_slp1(&self, slp_w: &str, is_right: bool) -> bool;
    fn restore_left_member_slp1(&self, slp_left: &str) -> Vec<String>;
    fn split_vowel_merger_slp1(&self, slp_w: &str) -> Vec<(String, String)>;
    fn stem_base_slp1(&self, slp_w: &str) -> Option<String>;
    fn is_merger_veto_slp1(&self, slp_tok: &str, pos: usize) -> bool;
    fn closed_sets(&self) -> ClosedSets;
}

pub struct MarisaLexicon {
    tries: HashMap<String, Map<Vec<u8>>>,
    closed: ClosedSets,
}

impl MarisaLexicon {
    pub fn load_from_dir(vocab_dir: &Path) -> Self {
        let mut tries = HashMap::new();
        for name in ["padas", "nominal-stems", "verb-stems", "avyayas", "dcs-stems"] {
            let fp = vocab_dir.join(format!("{name}.fst"));
            if fp.is_file() {
                if let Ok(bytes) = fs::read(&fp) {
                    if let Ok(m) = Map::new(bytes) {
                        tries.insert(name.to_string(), m);
                    }
                }
            }
        }
        let closed = load_closed_sets_from(&vocab_dir.join("misc-vocab.toml"));
        Self { tries, closed }
    }

    pub fn global() -> &'static MarisaLexicon {
        static INSTANCE: OnceLock<MarisaLexicon> = OnceLock::new();
        INSTANCE.get_or_init(|| Self::load_from_dir(&data_dir()))
    }
}

pub fn build_fst_from_tsv(tsv_path: &Path, fst_path: &Path) -> Result<usize, String> {
    let raw = fs::read_to_string(tsv_path).map_err(|e| e.to_string())?;
    let mut rows: Vec<(&str, u64)> = raw
        .lines()
        .filter_map(|line| {
            let (k, v) = line.split_once('\t')?;
            let cnt: u64 = v.trim().parse().ok()?;
            Some((k, cnt))
        })
        .collect();
    rows.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    rows.dedup_by(|a, b| a.0 == b.0);
    let f = fs::File::create(fst_path).map_err(|e| e.to_string())?;
    let mut builder = MapBuilder::new(BufWriter::new(f)).map_err(|e| e.to_string())?;
    for &(k, cnt) in &rows {
        builder.insert(k.as_bytes(), cnt).map_err(|e| e.to_string())?;
    }
    builder.finish().map_err(|e| e.to_string())?;
    Ok(rows.len())
}

fn load_closed_sets_from(misc_toml: &Path) -> ClosedSets {
    let mut upas = HashSet::new();
    let mut prons = HashSet::new();
    if let Ok(raw) = fs::read_to_string(misc_toml) {
        if let Ok(tbl) = raw.parse::<toml::Table>() {
            if let Some(arr) = tbl.get("upasargas").and_then(|v| v.as_array()) {
                for v in arr {
                    if let Some(w) = v.as_str() {
                        upas.insert(sanscript::transliterate(
                            w,
                            sanscript::Scheme::HarvardKyoto,
                            sanscript::Scheme::Slp1,
                        ));
                    }
                }
            }
            if let Some(arr) = tbl.get("pronouns").and_then(|v| v.as_array()) {
                for v in arr {
                    if let Some(w) = v.as_str() {
                        prons.insert(sanscript::transliterate(
                            w,
                            sanscript::Scheme::HarvardKyoto,
                            sanscript::Scheme::Slp1,
                        ));
                    }
                }
            }
        }
    }
    if upas.is_empty() {
        for s in [
            "pra", "upa", "apa", "ava", "anu", "nir", "nis", "dus", "dur", "vi", "sam", "saM",
            "ati", "aDi", "aBi", "prati", "pari", "su", "ud", "ut",
        ] {
            upas.insert(s.to_string());
        }
    }
    for s in [
        "te", "me", "tvA", "mA", "naH", "vaH", "asya", "ayam", "ayaM", "idam", "idaM", "etad",
        "etat", "tad", "tat", "tena", "tasmAt", "tasmAd", "yasya",
    ] {
        prons.insert(s.to_string());
    }
    let particles: HashSet<String> = [
        "ca", "vA", "eva", "iti", "api", "hi", "Di", "tu", "na", "no", "sma", "ha", "vE",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let mut all = HashSet::new();
    all.extend(upas.iter().cloned());
    all.extend(prons.iter().cloned());
    all.extend(particles.iter().cloned());
    all.insert("a".to_string());
    all.insert("an".to_string());
    all.insert("su".to_string());
    ClosedSets {
        upasargas: upas,
        pronouns: prons,
        particles,
        all,
    }
}

pub fn default_closed_sets() -> ClosedSets {
    load_closed_sets_from(&data_dir().join("misc-vocab.toml"))
}

impl HyphenLexicon for MarisaLexicon {
    fn word_count_slp1(&self, slp_w: &str) -> i64 {
        if slp_w.is_empty() {
            return 0;
        }
        if self.closed.all.contains(slp_w) {
            return 50;
        }
        let hk = slp1_to_hk(slp_w);
        let mut total = 0i64;
        for (name, tr) in &self.tries {
            if let Some(c) = tr.get(hk.as_bytes()) {
                let mult = if name == "dcs-stems" { 3 } else { 1 };
                total += (c as i64) * mult;
            }
        }
        total
    }

    fn stem_base_slp1(&self, slp_w: &str) -> Option<String> {
        let mut best_cand: Option<String> = None;
        let mut best_count = 0i64;
        for &(tail, finals) in INFLECTED_TAIL_FINALS {
            if slp_w.ends_with(tail) && slp_w.len() >= tail.len() + 2 {
                let pre = &slp_w[..slp_w.len() - tail.len()];
                if pre.len() < 2 || !pre.chars().any(is_vowel_slp) {
                    continue;
                }
                for &fin in finals {
                    if let (Some(f0), Some(p_last)) = (fin.chars().next(), pre.chars().last()) {
                        if is_vowel_slp(f0) && is_vowel_slp(p_last) {
                            continue;
                        }
                    }
                    let cand = format!("{pre}{fin}");
                    if cand.len() >= 2 {
                        let cnt = self.word_count_slp1(&cand);
                        if cnt >= 2 && cnt > best_count {
                            best_count = cnt;
                            best_cand = Some(cand);
                        }
                    }
                }
                if best_cand.is_some() {
                    return best_cand;
                }
            }
        }
        None
    }

    fn is_valid_member_slp1(&self, slp_w: &str, is_right: bool) -> bool {
        if slp_w.len() < 2 {
            return false;
        }
        if self.closed.all.contains(slp_w) || self.word_count_slp1(slp_w) >= 2 {
            return true;
        }
        if is_right
            && matches!(
                slp_w,
                "ja" | "jA"
                    | "jAH"
                    | "jam"
                    | "jaM"
                    | "da"
                    | "dA"
                    | "ga"
                    | "gA"
                    | "vit"
                    | "jYa"
                    | "jYaM"
                    | "jYaH"
            )
        {
            return true;
        }
        is_right && self.stem_base_slp1(slp_w).is_some()
    }

    fn restore_left_member_slp1(&self, slp_left: &str) -> Vec<String> {
        let mut cands = Vec::new();
        if slp_left.len() >= 2 {
            if let Some(stem) = slp_left.strip_suffix('y') {
                cands.push(format!("{stem}i"));
                cands.push(format!("{stem}I"));
            } else if let Some(stem) = slp_left.strip_suffix('v') {
                cands.push(format!("{stem}u"));
                cands.push(format!("{stem}U"));
            }
        }
        if slp_left.len() >= 3 {
            if slp_left.ends_with('r')
                || slp_left.ends_with('s')
                || slp_left.ends_with('S')
                || slp_left.ends_with('z')
            {
                cands.push(format!("{}H", &slp_left[..slp_left.len() - 1]));
            } else if let Some(stem) = slp_left.strip_suffix('o') {
                cands.push(format!("{stem}aH"));
            } else if slp_left.ends_with('d')
                || slp_left.ends_with('j')
                || slp_left.ends_with('c')
                || slp_left.ends_with('l')
            {
                cands.push(format!("{}t", &slp_left[..slp_left.len() - 1]));
            } else if let Some(stem) = slp_left.strip_suffix('g') {
                cands.push(format!("{stem}k"));
            }
        }
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for c in cands {
            if self.is_valid_member_slp1(&c, true) && seen.insert(c.clone()) {
                out.push(c);
            }
        }
        if self.word_count_slp1(slp_left) >= 1 && seen.insert(slp_left.to_string()) {
            out.push(slp_left.to_string());
        }
        if out.is_empty() {
            out.push(slp_left.to_string());
        }
        out
    }

    fn split_vowel_merger_slp1(&self, slp_w: &str) -> Vec<(String, String)> {
        if slp_w.len() < 5 {
            return Vec::new();
        }
        let bytes = slp_w.as_bytes();
        let mut scored: Vec<(i64, String, String)> = Vec::new();
        for p in 1..bytes.len() - 1 {
            let ch = bytes[p] as char;
            let Some(exps) = merger_exps(ch) else {
                continue;
            };
            let l_pre = &slp_w[..p];
            let r_rest = &slp_w[p + 1..];
            for &(lv, rv) in exps {
                let lu = format!("{l_pre}{lv}");
                let ru = format!("{rv}{r_rest}");
                if self.is_valid_member_slp1(&lu, false) && self.is_valid_member_slp1(&ru, true) {
                    let sc = self.word_count_slp1(&lu).min(50) + self.word_count_slp1(&ru).min(50);
                    scored.push((sc, lu, ru));
                }
            }
        }
        scored.sort_by(|a, b| (-a.0, a.1.len()).cmp(&(-b.0, b.1.len())));
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for (_, lu, ru) in scored {
            if seen.insert((lu.clone(), ru.clone())) {
                out.push((lu, ru));
                if out.len() >= 2 {
                    break;
                }
            }
        }
        out
    }

    fn is_merger_veto_slp1(&self, slp_tok: &str, pos: usize) -> bool {
        let bytes = slp_tok.as_bytes();
        if pos < 1 || pos >= bytes.len().saturating_sub(1) {
            return false;
        }
        let Some(exps) = merger_exps(bytes[pos] as char) else {
            return false;
        };
        let left_full = &slp_tok[..=pos];
        let right_raw = &slp_tok[pos + 1..];
        let l_pre = &slp_tok[..pos];
        for &(lv, rv) in exps {
            let lu = format!("{l_pre}{lv}");
            let ru = format!("{rv}{right_raw}");
            if self.is_valid_member_slp1(&lu, false) && self.is_valid_member_slp1(&ru, true) {
                if self.word_count_slp1(left_full) >= 6
                    && self.is_valid_member_slp1(right_raw, true)
                    && self.word_count_slp1(&lu) < 10
                {
                    continue;
                }
                return true;
            }
        }
        false
    }

    fn closed_sets(&self) -> ClosedSets {
        self.closed.clone()
    }
}

pub fn word_count_slp1(slp_w: &str) -> i64 {
    MarisaLexicon::global().word_count_slp1(slp_w)
}
pub fn is_valid_member_slp1(slp_w: &str, is_right: bool) -> bool {
    MarisaLexicon::global().is_valid_member_slp1(slp_w, is_right)
}
pub fn restore_left_member_slp1(slp_left: &str) -> Vec<String> {
    MarisaLexicon::global().restore_left_member_slp1(slp_left)
}
pub fn split_vowel_merger_slp1(slp_w: &str) -> Vec<(String, String)> {
    MarisaLexicon::global().split_vowel_merger_slp1(slp_w)
}
pub fn stem_base_slp1(slp_w: &str) -> Option<String> {
    MarisaLexicon::global().stem_base_slp1(slp_w)
}
pub fn is_merger_veto_slp1(slp_tok: &str, pos: usize) -> bool {
    MarisaLexicon::global().is_merger_veto_slp1(slp_tok, pos)
}

pub fn list_ramanuj_iya_source_files() -> Vec<String> {
    let toml_path = data_dir().join("rAmAnujIya-sources.toml");
    let Ok(raw) = fs::read_to_string(&toml_path) else {
        return Vec::new();
    };
    let Ok(tbl) = raw.parse::<toml::Table>() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(arr) = tbl.get("source").and_then(|v| v.as_array()) {
        for entry in arr {
            let Some(p_str) = entry.get("path").and_then(|v| v.as_str()) else {
                continue;
            };
            let p = Path::new(p_str);
            if p.is_file() && !p_str.ends_with("_index.md") {
                out.push(p_str.to_string());
            } else if p.is_dir() {
                let mut found: Vec<String> = WalkDir::new(p)
                    .into_iter()
                    .filter_map(|e| e.ok())
                    .filter(|e| e.file_type().is_file())
                    .map(|e| e.path().to_string_lossy().into_owned())
                    .filter(|s| s.ends_with(".md") && !s.ends_with("_index.md"))
                    .collect();
                found.sort();
                out.extend(found);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_marisa_trie_lookup() {
        let lex = MarisaLexicon::global();
        if data_dir().join("padas.fst").is_file() {
            assert!(lex.word_count_slp1("rAmaH") >= 3);
            assert!(lex.word_count_slp1("DarmaH") >= 5);
            assert_eq!(lex.word_count_slp1("ca"), 50);
            assert!(lex.is_valid_member_slp1("rAmaH", true));
        }
    }
}

impl crate::sanskrit::accent::samasa::SamasaLexicon for MarisaLexicon {
    fn is_valid_member_slp1(&self, slp_w: &str, is_right: bool) -> bool {
        HyphenLexicon::is_valid_member_slp1(self, slp_w, is_right)
    }
    fn restore_left_member_slp1(&self, slp_left: &str) -> Vec<String> {
        HyphenLexicon::restore_left_member_slp1(self, slp_left)
    }
    fn split_vowel_merger_slp1(&self, slp_w: &str) -> Vec<(String, String)> {
        HyphenLexicon::split_vowel_merger_slp1(self, slp_w)
    }
    fn stem_base_slp1(&self, slp_w: &str) -> Option<String> {
        HyphenLexicon::stem_base_slp1(self, slp_w)
    }
    fn word_count_slp1(&self, slp_w: &str) -> i64 {
        HyphenLexicon::word_count_slp1(self, slp_w) as i64
    }
    fn hyphenate_word(&self, word: &str) -> String {
        crate::sanskrit::hyphenator::hyphene(word, false)
    }
}
