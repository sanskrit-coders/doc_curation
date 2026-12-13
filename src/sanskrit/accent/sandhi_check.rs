//! Port of `doc_curation.sanskrit.accent.sandhi_check`.
//! Pure algorithmic forward-sandhi verifier in SLP1.

use fancy_regex::Regex as FRegex;
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

use sanscript::accent as sa;

fn slp_vowels() -> &'static HashSet<char> {
    static V: OnceLock<HashSet<char>> = OnceLock::new();
    V.get_or_init(|| "aAiIuUfFxXeEoO".chars().collect())
}
fn slp_voiced_cons() -> &'static HashSet<char> {
    static V: OnceLock<HashSet<char>> = OnceLock::new();
    V.get_or_init(|| "gGNjJYqQRdDnbBmyrlvhM".chars().collect())
}
fn slp_voiceless_cons() -> &'static HashSet<char> {
    static V: OnceLock<HashSet<char>> = OnceLock::new();
    V.get_or_init(|| "kKcCwWtTpPSzs".chars().collect())
}

fn r_final_slp() -> &'static HashSet<&'static str> {
    static V: OnceLock<HashSet<&'static str>> = OnceLock::new();
    V.get_or_init(|| {
        [
            "punaH","punar","antaH","antar","svaH","svar","suvaH","suvar",
            "mahaH","mahar","prAtaH","prAtar","ahaH","ahar","kaH","kar","akaH","akar",
            "pitaH","mAtaH","BrAtaH","svasaH","duhitaH","savitaH","hotaH",
            "DAtaH","tvazwaH","netaH","viDAtaH","bahiH","bahir",
            "avaH","AvaH","vaH","vivaH","vAH","vAr",
        ].into_iter().collect()
    })
}

const R_FINAL_SUFFIXES: &[&str] = &["punaH", "antaH", "svaH", "prAtaH", "ahaH", "taH"];

fn pronoun_su_lopa() -> &'static HashSet<&'static str> {
    static V: OnceLock<HashSet<&'static str>> = OnceLock::new();
    V.get_or_init(|| ["saH","ezaH","syaH"].into_iter().collect())
}

fn special_left_words() -> &'static HashSet<&'static str> {
    static V: OnceLock<HashSet<&'static str>> = OnceLock::new();
    V.get_or_init(|| {
        let mut s: HashSet<&'static str> = pronoun_su_lopa().clone();
        for x in r_final_slp().iter() { s.insert(x); }
        for x in ["A","nu","iti","eva","hf","asmi","Bava","aDUzata","sTa","syAma","viSvasya","viSvavAra","sadanA","ca","Gora","vidita","garBaH","rAjA","vyAcakzva","cakzva","dravantA","dravaMtA","saMvatsara","AsiTa","mAtA","hotA","pitarA"] {
            s.insert(x);
        }
        s
    })
}

fn verified_hiatus_slp_pairs() -> &'static HashSet<(&'static str, &'static str)> {
    static V: OnceLock<HashSet<(&'static str, &'static str)>> = OnceLock::new();
    V.get_or_init(|| {
        [
            ("A","aham"),("A","ayam"),("AsiTa","upa"),("hf","iti"),("asmi","fk"),
            ("Bava","AtmA"),("aDUzata","astozata"),("sTa","apsukzitaH"),("syAma","upayAmagfhItaH"),
            ("viSvasya","arizwyE"),("viSvavAra","upa"),("viSvavAra","upo"),("sadanA","akarma"),
            ("ca","iMdrAya"),("ca","indrAya"),("Gora","Asan"),("vidita","AmantritaH"),
            ("vidita","AmaMtritaH"),("garBaH","ulbena"),("rAjA","iti"),("vyAcakzva","iti"),
            ("cakzva","iti"),("dravantA","A"),("dravaMtA","A"),("saMvatsara","Asa"),
            ("mAtA","AByAm"),("hotA","eva"),("pitarA","aSvinA"),("lokaMpfRA","AtmanA"),
            ("vikftyA","itaH"),("pratizWA","aTa"),("nicuMpuRa","ava"),("sTa","iti"),
            ("hotA","aMnam"),("Ekzata","ime"),("tava","ut"),
        ].into_iter().collect()
    })
}

fn long_vowel(c: char) -> Option<char> {
    match c {
        'a'|'A' => Some('A'),
        'i'|'I' => Some('I'),
        'u'|'U' => Some('U'),
        'f'|'F' => Some('F'),
        'e'|'E' => Some('e'),
        'o'|'O' => Some('o'),
        _ => None,
    }
}

const VOICED_ASP_PAIRS: &[(&str,&str)] = &[
    ("dD","D"),("tT","T"),("bB","B"),("gG","G"),("jJ","J"),("qQ","Q"),("kK","K"),("pP","P"),("wW","W"),
];

fn stop_table(c: char) -> Option<(char,char,char)> {
    match c {
        'k'|'g' => Some(('k','g','G')),
        'w'|'q' => Some(('w','q','Q')),
        'p'|'b' => Some(('p','b','B')),
        _ => None,
    }
}
fn avasana_stop_swap(c: char) -> Option<char> {
    match c {
        't'=>Some('d'),'d'=>Some('t'),'k'=>Some('g'),'g'=>Some('k'),'w'=>Some('q'),'q'=>Some('w'),'p'=>Some('b'),'b'=>Some('p'), _=>None
    }
}

// ---------- SLP1 transliteration (minimal, Devanagari <-> SLP1) ----------
// The sanscript crate does not currently expose SLP1 scheme; we implement the
// standard mapping here. Accent stripping delegates to sanscript::accent.

fn dev_to_slp1_char(c: char) -> Option<&'static str> {
    Some(match c {
        'अ'=>"a",'आ'=>"A",'इ'=>"i",'ई'=>"I",'उ'=>"u",'ऊ'=>"U",'ऋ'=>"f",'ॠ'=>"F",'ऌ'=>"x",'ॡ'=>"X",
        'ए'=>"e",'ऐ'=>"E",'ओ'=>"o",'औ'=>"O",
        'ा'=>"A",'ि'=>"i",'ी'=>"I",'ु'=>"u",'ू'=>"U",'ृ'=>"f",'ॄ'=>"F",'ॢ'=>"x",'ॣ'=>"X",
        'े'=>"e",'ै'=>"E",'ो'=>"o",'ौ'=>"O",
        'क'=>"k",'ख'=>"K",'ग'=>"g",'घ'=>"G",'ङ'=>"N",
        'च'=>"c",'छ'=>"C",'ज'=>"j",'झ'=>"J",'ञ'=>"Y",
        'ट'=>"w",'ठ'=>"W",'ड'=>"q",'ढ'=>"Q",'ण'=>"R",
        'त'=>"t",'थ'=>"T",'द'=>"d",'ध'=>"D",'न'=>"n",
        'प'=>"p",'फ'=>"P",'ब'=>"b",'भ'=>"B",'म'=>"m",
        'य'=>"y",'र'=>"r",'ल'=>"l",'व'=>"v",'श'=>"S",'ष'=>"z",'स'=>"s",'ह'=>"h",
        'ं'=>"M",'ः'=>"H",'ँ'=>"~",'़'=>"",
        'ऽ'=>"'",
        '्'=>"",
        '०'=>"0",'१'=>"1",'२'=>"2",'३'=>"3",'४'=>"4",'५'=>"5",'६'=>"6",'७'=>"7",'८'=>"8",'९'=>"9",
        'ॐ'=>"oM",
        _ => return None,
    })
}

pub fn devanagari_to_slp1(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        // Handle consonant + virama/vowel-sign logic
        let is_cons = matches!(c, 'क'|'ख'|'ग'|'घ'|'ङ'|'च'|'छ'|'ज'|'झ'|'ञ'|'ट'|'ठ'|'ड'|'ढ'|'ण'|'त'|'थ'|'द'|'ध'|'न'|'प'|'फ'|'ब'|'भ'|'म'|'य'|'र'|'ल'|'व'|'श'|'ष'|'स'|'ह'|'ळ');
        if c == 'ळ' {
            out.push('L'); // will be normalized later
            i += 1;
            // check for virama
            if i < chars.len() && chars[i] == '्' { i += 1; }
            else if i < chars.len() {
                if let Some(m) = vowel_sign_to_slp1(chars[i]) { out.push_str(m); i += 1; }
                else { out.push('a'); }
            } else { out.push('a'); }
            continue;
        }
        if is_cons {
            if let Some(tok) = dev_to_slp1_char(c) { out.push_str(tok); }
            i += 1;
            if i < chars.len() && chars[i] == '्' {
                i += 1; // virama: no inherent vowel
            } else if i < chars.len() {
                if let Some(m) = vowel_sign_to_slp1(chars[i]) { out.push_str(m); i += 1; }
                else { out.push('a'); }
            } else {
                out.push('a');
            }
            continue;
        }
        if let Some(tok) = dev_to_slp1_char(c) {
            out.push_str(tok);
        } else {
            // passthrough unknown
            out.push(c);
        }
        i += 1;
    }
    out
}

fn vowel_sign_to_slp1(c: char) -> Option<&'static str> {
    match c {
        'ा'=>Some("A"),'ि'=>Some("i"),'ी'=>Some("I"),'ु'=>Some("u"),'ू'=>Some("U"),'ृ'=>Some("f"),'ॄ'=>Some("F"),'ॢ'=>Some("x"),'ॣ'=>Some("X"),
        'े'=>Some("e"),'ै'=>Some("E"),'ो'=>Some("o"),'ौ'=>Some("O"), _ => None
    }
}

pub fn slp1_to_devanagari(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    let mut pending_cons: Option<char> = None;
    while i < chars.len() {
        let c = chars[i];
        let is_vowel = matches!(c,'a'|'A'|'i'|'I'|'u'|'U'|'f'|'F'|'x'|'X'|'e'|'E'|'o'|'O');
        let is_cons = matches!(c,'k'|'K'|'g'|'G'|'N'|'c'|'C'|'j'|'J'|'Y'|'w'|'W'|'q'|'Q'|'R'|'t'|'T'|'d'|'D'|'n'|'p'|'P'|'b'|'B'|'m'|'y'|'r'|'l'|'v'|'S'|'z'|'s'|'h'|'L');
        if let Some(cons) = pending_cons {
            if is_vowel {
                out.push_str(slp1_cons_to_dev(cons));
                if c != 'a' { out.push_str(slp1_vowel_sign(c)); }
                pending_cons = None;
                i += 1;
                continue;
            } else {
                out.push_str(slp1_cons_to_dev(cons));
                out.push('्');
                pending_cons = None;
                // fallthrough to process current char
            }
        }
        if is_cons {
            pending_cons = Some(c);
            i += 1;
            continue;
        }
        if is_vowel {
            out.push_str(slp1_ind_vowel(c));
            i += 1;
            continue;
        }
        match c {
            'M' => out.push('ं'),
            'H' => out.push('ः'),
            '~' => out.push('ँ'),
            '\'' => out.push('ऽ'),
            _ => out.push(c),
        }
        i += 1;
    }
    if let Some(cons) = pending_cons {
        out.push_str(slp1_cons_to_dev(cons));
        out.push('्');
    }
    out
}

fn slp1_cons_to_dev(c: char) -> &'static str {
    match c {
        'k'=>"क",'K'=>"ख",'g'=>"ग",'G'=>"घ",'N'=>"ङ",
        'c'=>"च",'C'=>"छ",'j'=>"ज",'J'=>"झ",'Y'=>"ञ",
        'w'=>"ट",'W'=>"ठ",'q'=>"ड",'Q'=>"ढ",'R'=>"ण",
        't'=>"त",'T'=>"थ",'d'=>"द",'D'=>"ध",'n'=>"न",
        'p'=>"प",'P'=>"फ",'b'=>"ब",'B'=>"भ",'m'=>"म",
        'y'=>"य",'r'=>"र",'l'=>"ल",'v'=>"व",
        'S'=>"श",'z'=>"ष",'s'=>"स",'h'=>"ह",'L'=>"ळ",
        _ => "",
    }
}
fn slp1_ind_vowel(c: char) -> &'static str {
    match c {
        'a'=>"अ",'A'=>"आ",'i'=>"इ",'I'=>"ई",'u'=>"उ",'U'=>"ऊ",
        'f'=>"ऋ",'F'=>"ॠ",'x'=>"ऌ",'X'=>"ॡ",'e'=>"ए",'E'=>"ऐ",'o'=>"ओ",'O'=>"औ",
        _ => "",
    }
}
fn slp1_vowel_sign(c: char) -> &'static str {
    match c {
        'A'=>"ा",'i'=>"ि",'I'=>"ी",'u'=>"ु",'U'=>"ू",
        'f'=>"ृ",'F'=>"ॄ",'x'=>"ॢ",'X'=>"ॣ",'e'=>"े",'E'=>"ै",'o'=>"ो",'O'=>"ौ",
        _ => "",
    }
}

/// Normalize Devanagari saṁhitā or padapāṭha text before SLP1 conversion.
pub fn clean_deva_for_sandhi(text: &str) -> String {
    let mut s = Regex::new(r"(?m)^\[\^[^\]]+\]:.*$").unwrap().replace_all(text, " ").into_owned();
    s = Regex::new(r"\[\^[^\]]+\]").unwrap().replace_all(&s, " ").into_owned();
    s = Regex::new(r"<[^>]+>").unwrap().replace_all(&s, " ").into_owned();
    s = Regex::new(r"\[\[([^|\]]+)\|([^\]]+)\]\]").unwrap().replace_all(&s, "$1").into_owned();
    // [[...]] spanning lines
    let re_bracket = FRegex::new(r"(?s)\[\[.*?\]\]").unwrap();
    s = re_bracket.replace_all(&s, " ").into_owned();
    let re_plus = FRegex::new(r"(?s)\+\+\+\(.*?\)\+\+\+").unwrap();
    s = re_plus.replace_all(&s, " ").into_owned();
    s = Regex::new(r"\[\d+\]|\(\d+\)").unwrap().replace_all(&s, " ").into_owned();
    s = sa::strip_accents(&s);
    // Drop strikethrough deletions and brief inline textual-variant / ŚB pratīka parentheticals.
    let re_strike = FRegex::new(r"\(?~~.*?~~\)?").unwrap();
    s = re_strike.replace_all(&s, "").into_owned();
    let re_paren = Regex::new(r"\([\u0900-\u097f\u1cd0-\u1cff\sऽ]{1,8}\)").unwrap();
    s = re_paren.replace_all(&s, "").into_owned();
    s = s.replace("ॐ", "ओम्").replace("शिश्ञ", "शिश्न");
    s = s.replace('\u{200c}', "").replace('\u{200d}', "").replace('`', "");
    // (?<=[\u0900-\u097f\u1cd0-\u1cff\ua8f3]):
    let re_colon = FRegex::new(r"(?<=[\u0900-\u097f\u1cd0-\u1cff\ua8f3]):").unwrap();
    s = re_colon.replace_all(&s, "ः").into_owned();
    // Normalize Taittirīya and Śatapatha (Mādhyandina `ᳫ`, Kāṇva `ꣳ`) anunāsika marks to anusvāra.
    for (src, dst) in [
        ("ᳵ","ः"),("ᳶ","ः"),
        ("ᳫँ᳭","ं"),("ᳫं᳭","ं"),("ᳫँ","ं"),("ᳫं","ं"),("ᳫ","ं"),("\u{A8F3}","ं"),
        ("᳭",""),("ᳮ",""),("᳟",""),
        ("व्विं","ंवि"),("य्यिं","ंयि"),("व्वृं","ंवृ"),("सव्विं","संवि"),
        ("व्व्ँ","ंव"),("य्य्ँ","ंय"),("ल्ल्ँ","ंल"),
        ("वँय","ंव्य"),("वँव","ंव"),
        ("व्ँ","ं"),("य्ँ","ं"),("ल्ँ","ं"),("ँ","ं"),
    ] {
        s = s.replace(src, dst);
    }
    s = s.replace('ऽ', "").replace('३', "");
    s = Regex::new(r#"[०-९0-9।॥,;.?!\"'""''—–_()\[\]{}+*/\\|<>=-]"#).unwrap().replace_all(&s, " ").into_owned();
    s
}

fn to_raw_slp(deva_text: &str) -> String {
    let s = clean_deva_for_sandhi(deva_text);
    let mut slp = devanagari_to_slp1(&s);
    slp = Regex::new(r"[^a-zA-Z|]").unwrap().replace_all(&slp, "").into_owned();
    slp.replace('L', "q").replace('|', "Q")
}

fn canonical_geminates_impl(slp: &str) -> String {
    let mut s = slp.to_string();
    for (a,b) in VOICED_ASP_PAIRS {
        s = s.replace(a,b);
    }
    s = s.replace("cC","C").replace("tS","C");
    // Taittirīya & Mādhyandina gemination after r and before semivowels y/v/r.
    s = FRegex::new(r"r([kKgGNcCjJYqQdDnbBmylvh])\1").unwrap().replace_all(&s, "r$1").into_owned();
    s = FRegex::new(r"([tdnmyvl])\1([yv])").unwrap().replace_all(&s, "$1$2").into_owned();
    // Vedic metrical distraction (-iya- <-> -ya-, suva <-> sva, tanuv- <-> tanv-).
    s = Regex::new(r"([kKgGNcCjJYqQRtTdDnpPbBmyrlvSzsh])iy([aAiIuUeEoO])").unwrap().replace_all(&s, "${1}y${2}").into_owned();
    for (sv_a, sv_b) in [
        ("suvaH","svaH"),("suvar","svar"),("suvaS","svaS"),("suvas","svas"),
        ("tanuve","tanve"),("tanuvE","tanvE"),("tanuvA","tanvA"),
    ] {
        s = s.replace(sv_a, sv_b);
    }
    // Normalize OCR ङ/ड confusion and homorganic nasals to M + consonant (loop until idempotent for 3-consonant clusters like mny/mmr).
    s = Regex::new(r"q([kKgG])").unwrap().replace_all(&s, "M$1").into_owned();
    let mut prev = String::new();
    while prev != s {
        prev = s.clone();
        s = Regex::new(r"[NYRnm]([kKgGcCjJwWqQtTdDpPbBnmlvyrSzsh])").unwrap().replace_all(&s, "M$1").into_owned();
        s = Regex::new(r"M{2,}").unwrap().replace_all(&s, "M").into_owned();
    }
    s = s.replace("Mts","Ms").replace("nts","Ms").replace("MtS","MS");
    for (dbl, single) in [("ss","s"),("SS","S"),("zz","z"),("tt","t"),("dd","d"),("jj","j"),("cc","c"),("ll","l"),("vv","v"),("yy","y")] {
        s = s.replace(dbl, single);
    }
    s
}

fn canonical_geminates_cache() -> &'static Mutex<HashMap<String,String>> {
    static C: OnceLock<Mutex<HashMap<String,String>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Collapse recensional consonant geminates, epentheses, and orthographic variants.
pub fn canonical_geminates(slp: &str) -> String {
    if let Ok(c) = canonical_geminates_cache().lock() {
        if let Some(v) = c.get(slp) { return v.clone(); }
    }
    let v = canonical_geminates_impl(slp);
    if let Ok(mut c) = canonical_geminates_cache().lock() {
        c.insert(slp.to_string(), v.clone());
    }
    v
}

fn to_norm_slp_cache() -> &'static Mutex<HashMap<String,String>> {
    static C: OnceLock<Mutex<HashMap<String,String>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Convert Devanagari text to canonicalized SLP1 with ``ळ``/``ळ्ह`` normalized.
pub fn to_norm_slp(deva_text: &str) -> String {
    if let Ok(c) = to_norm_slp_cache().lock() {
        if let Some(v) = c.get(deva_text) { return v.clone(); }
    }
    let v = canonical_geminates(&to_raw_slp(deva_text));
    if let Ok(mut c) = to_norm_slp_cache().lock() {
        c.insert(deva_text.to_string(), v.clone());
    }
    v
}

/// Return possible SLP1 vowel-sandhi mid segments for ``v1 + v2``.
pub fn join_vowels(v1: char, v2: char) -> Vec<String> {
    let mut res: HashSet<String> = HashSet::new();
    if (v1 == 'a' || v1 == 'A') && (v2 == 'a' || v2 == 'A') {
        res.insert("A".to_string());
    } else if (v1 == 'i' || v1 == 'I') && (v2 == 'i' || v2 == 'I') {
        res.insert("I".to_string());
    } else if (v1 == 'u' || v1 == 'U') && (v2 == 'u' || v2 == 'U') {
        res.insert("U".to_string());
    } else if (v1 == 'f' || v1 == 'F') && (v2 == 'f' || v2 == 'F') {
        res.insert("F".to_string());
    } else if v1 == 'a' || v1 == 'A' {
        if v2 == 'i' || v2 == 'I' { res.insert("e".to_string()); }
        else if v2 == 'u' || v2 == 'U' { res.insert("o".to_string()); }
        else if v2 == 'f' || v2 == 'F' {
            // Include `f` prakṛtibhāva per पा॰ ६.१.१२८ ऋत्यकः.
            res.insert("ar".to_string()); res.insert("Ar".to_string());
            res.insert(format!("{}{}", v1, v2));
        } else if v2 == 'e' || v2 == 'E' {
            res.insert("E".to_string());
            if v1 == 'a' && v2 == 'e' { res.insert("e".to_string()); }
        } else if v2 == 'o' || v2 == 'O' {
            res.insert("O".to_string());
            if v1 == 'a' && v2 == 'o' { res.insert("o".to_string()); }
        }
    } else if v1 == 'i' || v1 == 'I' {
        res.insert(format!("y{}", v2));
    } else if v1 == 'u' || v1 == 'U' {
        res.insert(format!("v{}", v2));
        res.insert(format!("uv{}", v2));
    } else if v1 == 'f' || v1 == 'F' {
        res.insert(format!("r{}", v2));
    } else if v1 == 'e' {
        if v2 == 'a' {
            res.insert("e".to_string()); res.insert("ea".to_string()); res.insert("aya".to_string()); res.insert("aa".to_string());
        } else {
            res.insert(format!("ay{}", v2));
            res.insert(format!("a{}", v2));
            for m in join_vowels('a', v2) { res.insert(m); }
        }
    } else if v1 == 'E' {
        res.insert(format!("Ay{}", v2));
        res.insert(format!("A{}", v2));
        for m in join_vowels('A', v2) { res.insert(m); }
    } else if v1 == 'o' {
        if v2 == 'a' {
            res.insert("o".to_string()); res.insert("oa".to_string()); res.insert("ava".to_string()); res.insert("aa".to_string());
        } else {
            res.insert(format!("av{}", v2));
            res.insert(format!("a{}", v2));
            for m in join_vowels('a', v2) { res.insert(m); }
        }
    } else if v1 == 'O' {
        res.insert(format!("Av{}", v2));
        res.insert(format!("A{}", v2));
    }
    res.into_iter().collect()
}

/// Return Vedic ṣatva and ṇatva variants of initial consonant in ``r``.
pub fn right_variants(r: &str, after_retro_trigger: bool, after_r_pra_pari: bool) -> Vec<String> {
    let mut outs = vec![r.to_string()];
    if r.is_empty() { return outs; }
    let chars: Vec<char> = r.chars().collect();
    if after_retro_trigger && chars[0] == 's' {
        outs.push(format!("z{}", &r[chars[0].len_utf8()..]));
        if r.starts_with("st") { outs.push(format!("zw{}", &r[2..])); }
        else if r.starts_with("sT") { outs.push(format!("zW{}", &r[2..])); }
        else if r.starts_with("suno") || r.starts_with("sunu") || r.starts_with("sunv") {
            outs.push(format!("zuR{}", &r[3..]));
        }
    }
    if after_r_pra_pari && chars[0] == 'n' {
        outs.push(format!("R{}", &r[chars[0].len_utf8()..]));
    }
    if after_r_pra_pari && r.starts_with("an") && r.chars().count() > 2 {
        // पा॰ ८.४.१९ / उपसर्ग-णत्वम्: प्र + अनिति -> प्राणिति
        outs.push(format!("AR{}", &r[2..]));
    }
    outs
}

fn _vowel_sandhi(left: &str, right: &str, is_compound: bool, left_word_slp: &str) -> HashSet<String> {
    let mut outs: HashSet<String> = HashSet::new();
    let left_chars: Vec<char> = left.chars().collect();
    let right_chars: Vec<char> = right.chars().collect();
    let c_last = *left_chars.last().unwrap();
    let r0 = right_chars[0];
    if slp_vowels().contains(&r0) {
        let stem: String = left_chars[..left_chars.len()-1].iter().collect();
        for mid in join_vowels(c_last, r0) {
            let right_rest: String = right_chars[1..].iter().collect();
            outs.insert(format!("{}{}{}", stem, mid, right_rest));
        }
        // Preverb `आ` (`left_word_slp == "A"`) coalescing right-to-left with following vowel before joining preceding `a/A` (`च + एव + आ + इत` -> `चैवैत`).
        if left_word_slp == "A" && c_last == 'A' && matches!(r0, 'i'|'I'|'u'|'U'|'f'|'F') {
            let r_coal = if matches!(r0,'i'|'I') { "e" } else if matches!(r0,'u'|'U') { "o" } else { "ar" };
            // Python passes r_coal as v2 to join_vowels; when r_coal=="ar" (len 2) no branch matches, yielding empty.
            // Preserve that quirk.
            if r_coal.len() == 1 {
                let r_coal_char = r_coal.chars().next().unwrap();
                for mid2 in join_vowels('a', r_coal_char) {
                    let right_rest: String = right_chars[1..].iter().collect();
                    outs.insert(format!("{}{}{}", stem, mid2, right_rest));
                }
            }
        }
        // ŚB Brāhmaṇa vṛddhi `एव + इदम्` -> `एवैदम्` (e.g. ŚB 3.4.2.15 `यथा हैवैदम्`).
        if left_word_slp == "eva" && c_last == 'a' && right.starts_with("idam") {
            let right_rest: String = right_chars[1..].iter().collect();
            outs.insert(format!("{}{}{}", stem, "E", right_rest));
        }
        // Permit hiatus for pragṛhya (-ī/-ū/-e, monosyllabic nipāta u per पा॰ १.१.१४), non-compound -o (पा॰ ६.१.११५ / ओत्),
        // or clause-final finite verbs (-ti/-te/-nti/-nte) where Visvara prints a `-` dash without daṇḍa.
        let lw = if left_word_slp.is_empty() { left } else { left_word_slp };
        if c_last == 'I' || c_last == 'U' || c_last == 'e'
            || (!is_compound && (c_last == 'o' || lw == "u" || lw == "iti" || lw.ends_with("ti") || lw.ends_with("te") || lw.ends_with("nti") || lw.ends_with("nte"))) {
            outs.insert(format!("{}{}", left, right));
        }
    } else {
        outs.insert(format!("{}{}", left, right));
        if let Some(lv) = long_vowel(c_last) {
            let stem: String = left_chars[..left_chars.len()-1].iter().collect();
            outs.insert(format!("{}{}{}", stem, lv, right));
        }
        if (left_word_slp == "nu" || left.ends_with("nu")) && right.starts_with("vE") {
            // ŚB contraction `नु + वै` -> `न्वै` (and `न्वै + vowel` -> `न्वा + vowel`).
            let stem: String = left_chars[..left_chars.len()-1].iter().collect();
            outs.insert(format!("{}{}", stem, right));
        }
    }
    outs
}

fn _visarga_voiceless(left: &str, stem: &str, right: &str, allow_z: bool, zw_on_t: bool) -> HashSet<String> {
    let r0 = right.chars().next().unwrap();
    let mut res: HashSet<String> = HashSet::new();
    if r0 == 'c' || r0 == 'C' {
        res.insert(format!("{}S{}", stem, right)); return res;
    }
    if r0 == 'w' || r0 == 'W' {
        res.insert(format!("{}z{}", stem, right)); return res;
    }
    if r0 == 't' || r0 == 'T' {
        res.insert(format!("{}s{}", stem, right));
        if zw_on_t && right.starts_with('t') {
            res.insert(format!("{}zw{}", stem, &right[1..]));
        }
        return res;
    }
    if r0 == 'S' || r0 == 'z' || r0 == 's' {
        res.insert(format!("{}{}", stem, right));
        res.insert(format!("{}{}", left, right));
        return res;
    }
    res.insert(format!("{}{}", left, right));
    res.insert(format!("{}s{}", stem, right));
    if allow_z { res.insert(format!("{}z{}", stem, right)); }
    res
}

fn _visarga_sandhi(left: &str, right: &str, left_word_slp: &str) -> HashSet<String> {
    let mut outs: HashSet<String> = HashSet::new();
    outs.insert(format!("{}{}", left, right));
    let left_chars: Vec<char> = left.chars().collect();
    let c_last = *left_chars.last().unwrap();
    let stem: String = left_chars[..left_chars.len()-1].iter().collect();
    let stem_chars: Vec<char> = stem.chars().collect();
    let vp = stem_chars.last().copied();
    let r0 = right.chars().next().unwrap();

    if pronoun_su_lopa().contains(left_word_slp) {
        outs.insert(format!("{}{}", stem, right));
        if slp_vowels().contains(&r0) {
            for mid in join_vowels('a', r0) {
                let stem_minus1: String = stem_chars[..stem_chars.len().saturating_sub(1)].iter().collect();
                let right_rest: String = right.chars().skip(1).collect();
                outs.insert(format!("{}{}{}", stem_minus1, mid, right_rest));
            }
        }
    }
    if r_final_slp().contains(left_word_slp) || R_FINAL_SUFFIXES.iter().any(|sfx| left_word_slp.ends_with(sfx)) {
        if r0 == 'r' {
            if let Some(vp_c) = vp {
                if let Some(lv) = long_vowel(vp_c) {
                    let stem_minus1: String = stem_chars[..stem_chars.len()-1].iter().collect();
                    outs.insert(format!("{}{}{}", stem_minus1, lv, right));
                }
            }
        } else if slp_vowels().contains(&r0) || slp_voiced_cons().contains(&r0) {
            outs.insert(format!("{}r{}", stem, right));
        }
    }

    if c_last == 'r' {
        if r0 == 'r' {
            if let Some(vp_c) = vp {
                if let Some(lv) = long_vowel(vp_c) {
                    let stem_minus1: String = stem_chars[..stem_chars.len()-1].iter().collect();
                    outs.insert(format!("{}{}{}", stem_minus1, lv, right));
                }
            }
        }
        if slp_voiceless_cons().contains(&r0) {
            outs.insert(format!("{}H{}", stem, right));
            outs.insert(format!("{}{}", stem, right));
        }
        return outs;
    }

    if let Some(vp_c) = vp {
        if vp_c == 'a' {
            if slp_vowels().contains(&r0) {
                if r0 == 'a' {
                    let stem_minus1: String = stem_chars[..stem_chars.len()-1].iter().collect();
                    let right_rest: String = right.chars().skip(1).collect();
                    outs.insert(format!("{}o{}", stem_minus1, right_rest));
                    outs.insert(format!("{}o{}", stem_minus1, right));
                    outs.insert(format!("{}{}", stem, right));
                } else {
                    outs.insert(format!("{}{}", stem, right));
                    if left_word_slp == "vaH" {
                        // Vedic lengthening `वः + vowel -> वा + vowel` (e.g. ŚB 3.5.1.22 `यद्वा उपावर्तेय`).
                        let stem_minus1: String = stem_chars[..stem_chars.len()-1].iter().collect();
                        outs.insert(format!("{}A{}", stem_minus1, right));
                    }
                    for dv in join_vowels('a', r0) {
                        let stem_minus1: String = stem_chars[..stem_chars.len()-1].iter().collect();
                        let right_rest: String = right.chars().skip(1).collect();
                        outs.insert(format!("{}{}{}", stem_minus1, dv, right_rest));
                    }
                }
            } else if slp_voiced_cons().contains(&r0) {
                let stem_minus1: String = stem_chars[..stem_chars.len()-1].iter().collect();
                outs.insert(format!("{}o{}", stem_minus1, right));
                if r0 == 'r' {
                    outs.insert(format!("{}A{}", stem_minus1, right));
                }
            } else {
                let vis = _visarga_voiceless(left, &stem, right, true, false);
                outs.extend(vis);
                if (r0 == 's' || r0 == 'z') && left.ends_with("taH") {
                    // Vedic sandhi (VS 19.2 `परीतो षिञ्चता`): `-तः + सि/षि-` -> `-तो षि-` (पा॰ ८.३.१०६).
                    let stem_minus1: String = stem_chars[..stem_chars.len()-1].iter().collect();
                    outs.insert(format!("{}oz{}", stem_minus1, &right[1..]));
                }
            }
        } else if vp_c == 'A' {
            if slp_vowels().contains(&r0) || slp_voiced_cons().contains(&r0) {
                outs.insert(format!("{}{}", stem, right));
                if slp_vowels().contains(&r0) {
                    // Vedic -आः -> -आर् rhotacism before vowels (e.g. अभाः + उखा -> अभारुखा, आः, अपाः, अदाः).
                    outs.insert(format!("{}r{}", stem, right));
                    for dv in join_vowels('A', r0) {
                        let stem_minus1: String = stem_chars[..stem_chars.len()-1].iter().collect();
                        let right_rest: String = right.chars().skip(1).collect();
                        outs.insert(format!("{}{}{}", stem_minus1, dv, right_rest));
                    }
                }
            } else {
                let vis = _visarga_voiceless(left, &stem, right, false, false);
                outs.extend(vis);
            }
        } else {
            if r0 == 'r' {
                if let Some(lv) = long_vowel(vp_c) {
                    let stem_minus1: String = stem_chars[..stem_chars.len()-1].iter().collect();
                    outs.insert(format!("{}{}{}", stem_minus1, lv, right));
                }
            } else if slp_vowels().contains(&r0) || slp_voiced_cons().contains(&r0) {
                outs.insert(format!("{}r{}", stem, right));
            } else {
                let vis = _visarga_voiceless(left, &stem, right, true, true);
                outs.extend(vis);
            }
        }
    }
    outs
}

fn _nasal_sandhi(left: &str, right: &str, is_compound: bool) -> HashSet<String> {
    let left_chars: Vec<char> = left.chars().collect();
    let c_last = *left_chars.last().unwrap();
    let r0 = right.chars().next().unwrap();
    let stem: String = left_chars[..left_chars.len()-1].iter().collect();
    if c_last == 'N' || c_last == 'R' {
        // पा॰ ८.३.३२ ङ्मुणो नित्यम्: word-final -ङ्/-ण् geminates before any vowel after a short vowel (`उदङ् + उत्` -> `उदङ्ङुत्`).
        // पा॰ ८.३.२८ ङ्णोः कुक्टुक् शरि: optional `क`/`ट` augment before sibilants (`प्रत्यङ् + सोमो` -> `प्रत्यङ्क्सोमो`).
        let mut outs = HashSet::new();
        outs.insert(format!("{}{}", left, right));
        if slp_vowels().contains(&r0) {
            outs.insert(format!("{}{}{}", left, c_last, right));
            outs.insert(format!("{}M{}{}", stem, c_last, right));
        } else if r0 == 'S' || r0 == 'z' || r0 == 's' {
            let aug = if c_last == 'N' { "k" } else { "w" };
            outs.insert(format!("{}{}{}", left, aug, right));
        }
        return outs;
    }
    if c_last == 'm' || c_last == 'M' {
        let mut outs = HashSet::new();
        outs.insert(format!("{}m{}", stem, right));
        outs.insert(format!("{}M{}", stem, right));
        if !slp_vowels().contains(&r0) && (r0 == 'n' || r0 == 'l') {
            outs.insert(format!("{}{}{}", stem, r0, right));
        }
        return outs;
    }

    let vp = stem.chars().last();
    if slp_vowels().contains(&r0) {
        let mut outs = HashSet::new();
        outs.insert(format!("{}n{}", stem, right));
        if let Some(vp_c) = vp {
            if "aiuf".contains(vp_c) { outs.insert(format!("{}Mn{}", stem, right)); }
            if "AIUF".contains(vp_c) {
                outs.insert(format!("{}M{}", stem, right));
                outs.insert(format!("{}Mr{}", stem, right));
            }
        }
        return outs;
    }
    if r0 == 'c' || r0 == 'C' {
        let mut outs = HashSet::new();
        outs.insert(format!("{}MS{}", stem, right));
        outs.insert(format!("{}M{}", stem, right));
        return outs;
    }
    if r0 == 'w' || r0 == 'W' {
        let mut outs = HashSet::new();
        outs.insert(format!("{}Mz{}", stem, right));
        outs.insert(format!("{}M{}", stem, right));
        return outs;
    }
    if r0 == 't' || r0 == 'T' {
        let mut outs = HashSet::new();
        outs.insert(format!("{}Ms{}", stem, right));
        outs.insert(format!("{}M{}", stem, right));
        outs.insert(format!("{}{}", left, right));
        return outs;
    }
    if r0 == 'S' {
        let mut outs = HashSet::new();
        let right_rest: String = right.chars().skip(1).collect();
        outs.insert(format!("{}MC{}", stem, right_rest));
        outs.insert(format!("{}M{}", stem, right));
        outs.insert(format!("{}{}", left, right));
        return outs;
    }
    let mut outs = HashSet::new();
    outs.insert(format!("{}{}", left, right));
    outs.insert(format!("{}M{}", stem, right));
    if is_compound { outs.insert(format!("{}{}", stem, right)); }
    outs
}

fn _dental_stop_sandhi(left: &str, right: &str) -> HashSet<String> {
    let stem: String = left.chars().take(left.chars().count()-1).collect();
    let r0 = right.chars().next().unwrap();
    let mut outs = HashSet::new();
    outs.insert(format!("{}t{}", stem, right));
    if slp_vowels().contains(&r0) || "gGdDbByrv".contains(r0) {
        outs.insert(format!("{}d{}", stem, right));
    } else if r0 == 'h' {
        let right_rest: String = right.chars().skip(1).collect();
        outs.insert(format!("{}D{}", stem, right_rest));
        outs.insert(format!("{}dh{}", stem, right_rest));
    } else if "nmM".contains(r0) {
        outs.insert(format!("{}M{}", stem, right));
        outs.insert(format!("{}d{}", stem, right));
    } else if r0 == 'c' || r0 == 'C' {
        if r0 == 'C' { let right_rest: String = right.chars().skip(1).collect(); outs.insert(format!("{}C{}", stem, right_rest)); }
        else { outs.insert(format!("{}c{}", stem, right)); }
    } else if r0 == 'j' || r0 == 'J' {
        outs.insert(format!("{}j{}", stem, right));
    } else if r0 == 'w' || r0 == 'W' {
        outs.insert(format!("{}w{}", stem, right));
    } else if r0 == 'q' || r0 == 'Q' {
        outs.insert(format!("{}q{}", stem, right));
    } else if r0 == 'l' {
        outs.insert(format!("{}Ml{}", stem, right));
        outs.insert(format!("{}l{}", stem, right));
    } else if r0 == 'S' {
        let right_rest: String = right.chars().skip(1).collect();
        outs.insert(format!("{}C{}", stem, right_rest));
    } else if (right.starts_with("sT") || right.starts_with("st")) && (left.ends_with("ut") || left.ends_with("ud")) {
        outs.insert(format!("{}{}", stem, &right[1..]));
    }
    outs
}

fn _other_stop_sandhi(left: &str, right: &str) -> HashSet<String> {
    let left_chars: Vec<char> = left.chars().collect();
    let c_last = *left_chars.last().unwrap();
    let r0 = right.chars().next().unwrap();
    let stem: String = left_chars[..left_chars.len()-1].iter().collect();
    let (vl, vd, h_sub) = stop_table(c_last).unwrap();
    let mut outs = HashSet::new();
    outs.insert(format!("{}{}{}", stem, vl, right));
    if slp_vowels().contains(&r0) || slp_voiced_cons().contains(&r0) {
        outs.insert(format!("{}{}{}", stem, vd, right));
        if "nmM".contains(r0) { outs.insert(format!("{}M{}", stem, right)); }
        if r0 == 'h' {
            outs.insert(format!("{}{}{}", stem, h_sub, &right.chars().skip(1).collect::<String>()));
        }
    } else if (c_last == 'k' || c_last == 'g') && r0 == 'S' {
        let right_rest: String = right.chars().skip(1).collect();
        outs.insert(format!("{}kC{}", stem, right_rest));
        outs.insert(format!("{}kS{}", stem, right_rest));
    } else if c_last == 'w' || c_last == 'q' {
        if r0 == 's' {
            outs.insert(format!("{}wts{}", stem, &right[1..]));
        } else if r0 == 't' || r0 == 'T' {
            if r0 == 't' { outs.insert(format!("{}w{}", stem, right)); }
            else { let rr: String = right.chars().skip(1).collect(); outs.insert(format!("{}W{}", stem, rr)); }
        }
    }
    outs
}

fn vedic_natva_trigger_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[rfFz][aAiIuUeEoOyvhkKgGNpPbBmM]*$").unwrap())
}

/// Compute candidate canonicalized SLP1 strings from joining ``left + right_raw``.
pub fn sandhi_step(
    left: &str,
    right_raw: &str,
    is_compound: bool,
    left_word_slp: &str,
    allow_vedic_natva: bool,
) -> HashSet<String> {
    if left.is_empty() { return [canonical_geminates(right_raw)].into_iter().collect(); }
    if right_raw.is_empty() { return [canonical_geminates(left)].into_iter().collect(); }

    let left_chars: Vec<char> = left.chars().collect();
    let c_last = *left_chars.last().unwrap();
    let v_prev = if left_chars.len() >= 2 { Some(left_chars[left_chars.len()-2]) } else { None };
    let retro_trig = "iIuUfFeEoOrk".contains(c_last) || (c_last == 'H' && v_prev.map(|v| "iIuUfFeEoO".contains(v)).unwrap_or(false));
    let left_word = if left_word_slp.is_empty() { left } else { left_word_slp };
    let last3: String = left.chars().rev().take(3).collect::<Vec<_>>().into_iter().rev().collect();
    let natva_trig = left.ends_with("pra") || left.ends_with("pari") || left.ends_with("nir") || left.ends_with("niH")
        || left.ends_with("antar") || left.ends_with("aBIzu") || left.ends_with("mozu") || left.ends_with("Uzu")
        || last3.contains('r') || last3.contains('f')
        || (allow_vedic_natva && right_raw == "naH" && vedic_natva_trigger_re().is_match(left_word));

    let mut outs: HashSet<String> = HashSet::new();
    for right in right_variants(right_raw, retro_trig, natva_trig) {
        if slp_vowels().contains(&c_last) {
            outs.extend(_vowel_sandhi(left, &right, is_compound, left_word_slp));
        } else if c_last == 'H' || c_last == 's' || c_last == 'r' {
            outs.extend(_visarga_sandhi(left, &right, left_word_slp));
        } else if "mMnNR".contains(c_last) {
            outs.extend(_nasal_sandhi(left, &right, is_compound));
        } else if c_last == 't' || c_last == 'd' {
            outs.extend(_dental_stop_sandhi(left, &right));
        } else if stop_table(c_last).is_some() {
            outs.extend(_other_stop_sandhi(left, &right));
        } else {
            outs.insert(format!("{}{}", left, right));
        }
    }
    outs.into_iter().map(|o| canonical_geminates(&o)).collect()
}

fn word_to_slp_options_cache() -> &'static Mutex<HashMap<String, Vec<String>>> {
    static C: OnceLock<Mutex<HashMap<String, Vec<String>>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Convert a padapāṭha token (allowing ``-`` samāsa splits) to candidate SLP1 forms.
pub fn word_to_slp_options(pada_deva: &str) -> Vec<String> {
    if let Ok(c) = word_to_slp_options_cache().lock() {
        if let Some(v) = c.get(pada_deva) { return v.clone(); }
    }
    let parts: Vec<&str> = pada_deva.split('-').filter(|p| !p.trim().is_empty()).collect();
    if parts.is_empty() { return vec![String::new()]; }
    let mut cur: HashSet<String> = [to_norm_slp(parts[0])].into_iter().collect();
    for pt in parts.iter().skip(1) {
        let r_slp = to_norm_slp(pt);
        let mut nxt: HashSet<String> = HashSet::new();
        for c in &cur {
            nxt.extend(sandhi_step(c, &r_slp, true, c, true));
        }
        cur = nxt;
    }
    let mut res: HashSet<String> = HashSet::new();
    for c in &cur {
        res.insert(c.clone());
        if c.ends_with('s') {
            let mut t = c.clone(); t.pop(); t.push('H'); res.insert(t);
        }
    }
    let out: Vec<String> = res.into_iter().collect();
    if let Ok(mut c) = word_to_slp_options_cache().lock() {
        c.insert(pada_deva.to_string(), out.clone());
    }
    out
}

fn _matches_avasana_end(st: &str, target: &str) -> bool {
    if st == target { return true; }
    // पा॰ ८.४.५६ वाऽवसाने: optional devoicing/voicing of final stops at pause.
    if let Some(last) = st.chars().last() {
        if let Some(sw) = avasana_stop_swap(last) {
            let mut s2 = st.to_string(); s2.pop(); s2.push(sw);
            if s2 == target { return true; }
        }
    }
    if (st.ends_with('m') && format!("{}M", &st[..st.len()-1]) == target)
        || format!("{}M", st) == target
        || format!("{}n", st) == target
        || *st == format!("{}H", target) {
        return true;
    }
    if st.ends_with("aH") {
        let base = &st[..st.len()-2];
        if format!("{}o", base) == target || format!("{}", &st[..st.len()-1]) == target || format!("{}s", &st[..st.len()-1]) == target || format!("{}r", &st[..st.len()-1]) == target {
            return true;
        }
    }
    if st.ends_with("AH") {
        if st[..st.len()-1] == *target || format!("{}s", &st[..st.len()-1]) == target { return true; }
    }
    if st.ends_with('H') {
        let base = &st[..st.len()-1];
        if format!("{}r", base) == target || format!("{}s", base) == target { return true; }
    }
    if st.ends_with('O') && format!("{}Av", &st[..st.len()-1]) == target { return true; }
    if st.ends_with('E') && format!("{}Ay", &st[..st.len()-1]) == target { return true; }
    false
}

fn _prepare_target_and_pauses(mula_text: &str, pauses: Option<&str>) -> (String, HashSet<usize>) {
    let cleaned = Regex::new(r"<[^>]+>").unwrap().replace_all(mula_text, " ").into_owned();
    let target = to_norm_slp(&cleaned);
    let pauses = match pauses { Some(p) if !p.is_empty() => p, _ => return (target, HashSet::new()) };
    // Only explicit pause punctuation (not `\n` wraps without daṇḍa) creates pause offsets.
    let split_re_str = format!(r"(?:{}|\+\+\+[^+]*\+\+\+|[0-9\u0966-\u096f]+\s*[।॥]+)", pauses);
    let split_re = match FRegex::new(&split_re_str) { Ok(r) => r, Err(_) => return (target, HashSet::new()) };
    // split
    let mut raw_clauses: Vec<String> = Vec::new();
    let mut last = 0usize;
    // fancy-regex find_iter
    for m in split_re.find_iter(&cleaned) {
        if let Ok(mat) = m {
            let part = &cleaned[last..mat.start()];
            let rc = to_raw_slp(part);
            if !rc.is_empty() { raw_clauses.push(rc); }
            last = mat.end();
        }
    }
    let tail = &cleaned[last..];
    let rc = to_raw_slp(tail);
    if !rc.is_empty() { raw_clauses.push(rc); }

    if raw_clauses.len() <= 1 { return (target, HashSet::new()); }
    let joined: String = raw_clauses.concat();
    let canon_full = canonical_geminates(&joined);
    if canon_full == target {
        let mut pause_offsets: HashSet<usize> = HashSet::new();
        for k in 1..raw_clauses.len() {
            let prefix: String = raw_clauses[..k].concat();
            pause_offsets.insert(canonical_geminates(&prefix).chars().count());
        }
        return (target, pause_offsets);
    } else {
        let mut pause_offsets: HashSet<usize> = HashSet::new();
        let mut cum = String::new();
        for rc in raw_clauses[..raw_clauses.len()-1].iter() {
            cum.push_str(&canonical_geminates(rc));
            pause_offsets.insert(cum.chars().count());
        }
        return (target, pause_offsets);
    }
}

/// Verify whether ``padas_strs`` reconstruct ``mula_text`` under forward sandhi.
///
/// Returns `(ok, fail_pada_idx, target_window, matched_prefix)`.
pub fn verify_mantra_sandhi(
    padas_strs: &[String],
    mula_text: &str,
    pauses: Option<&str>,
    allow_vedic_natva: bool,
) -> (bool, i32, String, String) {
    // pauses=None means no pause offsets (Python passes None explicitly). Caller applies default.
    let (target, pause_offsets) = _prepare_target_and_pauses(mula_text, pauses);
    if target.is_empty() { return (true, -1, String::new(), String::new()); }

    let mut state_map: HashMap<String, String> = HashMap::new();
    state_map.insert(String::new(), String::new());
    let mut pluta_states: HashSet<String> = HashSet::new();
    let mut best_prefix = String::new();

    for (pi, pd) in padas_strs.iter().enumerate() {
        let is_pluta = pd.contains('३');
        let w_opts = word_to_slp_options(pd);
        let mut next_map: HashMap<String, String> = HashMap::new();
        let mut next_pluta: HashSet<String> = HashSet::new();
        for (st, last_wo) in &state_map {
            for wo in &w_opts {
                let mut cands = sandhi_step(st, wo, false, last_wo, allow_vedic_natva);
                if pluta_states.contains(st) || verified_hiatus_slp_pairs().contains(&(last_wo.as_str(), wo.as_str())) {
                    // पा॰ ६.१.१२५ प्लुतप्रगृह्या अचि नित्यम्: pluta vowel (३) or verified mantra pāda-break stays in hiatus.
                    cands.insert(format!("{}{}", st, wo));
                    if st.ends_with("aH") && !wo.is_empty() {
                        let r0 = wo.chars().next().unwrap();
                        if slp_vowels().contains(&r0) {
                            let st_base = &st[..st.len()-2];
                            cands.insert(format!("{}o{}", st_base, wo));
                        }
                    }
                }
                if !pause_offsets.is_empty() {
                    let st_char_len = st.chars().count();
                    if pause_offsets.contains(&st_char_len) {
                        cands.insert(format!("{}{}", st, wo));
                        if st.ends_with('m') {
                            let mut s2 = st.clone(); s2.pop(); s2.push('M');
                            cands.insert(format!("{}{}", s2, wo));
                        }
                    }
                    if st.ends_with('s') {
                        let st_minus1_len = st.chars().count().saturating_sub(1);
                        if pause_offsets.contains(&st_minus1_len) {
                            let st_minus1 = &st[..st.len()-1];
                            cands.insert(format!("{}H{}", st_minus1, wo));
                            cands.insert(format!("{}{}", st_minus1, wo));
                        }
                    }
                }
                for cand in cands {
                    let cand_chars: Vec<char> = cand.chars().collect();
                    let chk_len = if cand_chars.len() > 2 { cand_chars.len() - 2 } else { 0 };
                    let chk: String = cand_chars[..chk_len].iter().collect();
                    if target.starts_with(&chk) && cand_chars.len() <= target.chars().count() + 3 {
                        let should_insert = match next_map.get(&cand) {
                            None => true,
                            Some(existing_wo) => special_left_words().contains(wo.as_str()) && !special_left_words().contains(existing_wo.as_str()),
                        };
                        if should_insert { next_map.insert(cand.clone(), wo.clone()); }
                        if is_pluta { next_pluta.insert(cand.clone()); }
                        let cand_minus1_len = if cand_chars.len() > 1 { cand_chars.len()-1 } else { 0 };
                        let cand_minus1: String = cand_chars[..cand_minus1_len].iter().collect();
                        if cand.chars().count() > best_prefix.chars().count() && target.starts_with(&cand_minus1) {
                            best_prefix = cand.clone();
                        }
                    }
                }
            }
        }
        if next_map.is_empty() {
            let bp_len = best_prefix.chars().count();
            let start = bp_len.saturating_sub(4);
            let end = std::cmp::min(target.chars().count(), bp_len + 18);
            let rem_target: String = target.chars().skip(start).take(end-start).collect();
            let tail_start = best_prefix.chars().count().saturating_sub(12);
            let matched_prefix: String = best_prefix.chars().skip(tail_start).collect();
            return (false, pi as i32, rem_target, matched_prefix);
        }
        state_map = next_map;
        pluta_states = next_pluta;
    }

    if state_map.contains_key(&target) || state_map.keys().any(|st| _matches_avasana_end(st, &target)) {
        return (true, -1, String::new(), target);
    }

    let bp_len = best_prefix.chars().count();
    let start = bp_len.saturating_sub(4);
    let end = std::cmp::min(target.chars().count(), bp_len + 18);
    let rem_target: String = target.chars().skip(start).take(end-start).collect();
    let tail_start = best_prefix.chars().count().saturating_sub(12);
    let matched_prefix: String = best_prefix.chars().skip(tail_start).collect();
    (false, (padas_strs.len() as i32) - 1, rem_target, matched_prefix)
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_verify_mantra_sandhi_cases() {
        let cases: Vec<(Vec<&str>, &str, bool)> = vec![
            (vec!["पार्थिवस्य", "एकः", "इत्", "वशी"], "पार्थि॑व॒स्यैक॑ इद्व॒शी", true),
            (vec!["पार्थिवस्य", "एकम्", "इत्", "वशी"], "पार्थि॑व॒स्यैक॑ इद्व॒शी", false),
            (vec!["भव्यम्", "आः", "इदम्", "तत्"], "भव्य॑म् आ \nइ॒दन् तद्", true),
            (vec!["भव्यम्", "आ", "इदम्", "तत्"], "भव्य॑म् आ \nइ॒दन् तद्", false),
            (vec!["नः", "ऊनम्"], "न ऊनम्", true),
            (vec!["न", "ऊनम्"], "न ऊनम्", false),
            (vec!["दिव्याः", "आपः"], "दिव्या आपः", true),
            (vec!["दिव्या", "आपः"], "दिव्या आपः", false),
            (vec!["निपद्यते", "उप"], "निपद्यत उप", true),
            (vec!["निपद्यत", "उप"], "निपद्यत उप", false),
            (vec!["सः", "इदम्"], "स इदम्", true),
            (vec!["स", "इदम्"], "स इदम्", false),
            (vec!["स्वधाः", "अमृताः"], "स्वधा अमृताः", true),
            (vec!["स्वधा", "अमृताः"], "स्वधा अमृताः", false),
            (vec!["अजिह्वाः", "असश्चत"], "अजिह्वा असश्चत", true),
            (vec!["अजिह्वा", "असश्चत"], "अजिह्वा असश्चत", false),
            (vec!["विश्वाः", "आशाः"], "विश्वा आशा", true),
            (vec!["विश्वा", "आशा"], "विश्वा आशा", false),
            (vec!["ज्योतिः-भाः", "असि"], "ज्योतिर्भा असि", true),
            (vec!["ज्योतिः-भा", "असि"], "ज्योतिर्भा असि", false),
            (vec!["कः", "अस्मै"], "करस्मै", true),
            (vec!["इमे", "ऋतवः"], "इम ऋतवः", true),
            (vec!["ते", "अस्मे"], "ते अस्मे", true),
            (vec!["अमी", "अत्र"], "अमी अत्र", true),
            (vec!["अथो", "अहम्"], "अथो अहम्", true),
            (vec!["तदा", "इदम्"], "तदा इदम्", false),
            (vec!["राम", "अत्र"], "राम अत्र", false),
            (vec!["अथो", "उत"], "अथो उत", true),
            (vec!["अथो-उत"], "अथोउत", false),
            (vec!["अद्य", "अग्ने"], "अद्य । अग्ने", true),
            (vec!["अद्य", "अग्ने"], "अद्य\nअग्ने", false),
            (vec!["परस्तात्", "तम्", "एवम्"], "परस्तात् । तमेवं", true),
        ];
        for (padas, mula, expected) in cases {
            let p: Vec<String> = padas.iter().map(|s| s.to_string()).collect();
            let (ok, _, _, _) = verify_mantra_sandhi(&p, mula, Some(r"[।॥;]+"), true);
            assert_eq!(ok, expected, "padas={:?} mula={}", padas, mula);
        }
    }

    #[test]
    fn test_word_to_slp_options_compound_sandhi() {
        let opts = word_to_slp_options("ज्योतिः-भाः");
        assert!(opts.contains(&"jyotirBAH".to_string()) || opts.contains(&"jyotirBAs".to_string()));
        let opts2 = word_to_slp_options("सत्-कृतम्");
        assert!(opts2.contains(&"satkftam".to_string()));
    }

    #[test]
    fn test_verify_mantra_sandhi_vedic_natva() {
        let padas: Vec<String> = ["इह᳓", "आ᳓युषे", "नः", "घृत᳓म्", "अत्तु", "देवः᳓"].iter().map(|s| s.to_string()).collect();
        let mula = "इहायुषेणो घृतम् अत्तु देवः ॥";
        let (ok_default, _, _, _) = verify_mantra_sandhi(&padas, mula, Some(r"[।॥;]+"), true);
        assert!(ok_default);
        let (ok_strict, _, _, _) = verify_mantra_sandhi(&padas, mula, Some(r"[।॥;]+"), false);
        assert!(!ok_strict);
        let p2: Vec<String> = ["सः","नः","दधातु"].iter().map(|s| s.to_string()).collect();
        let (ok_bad, _, _, _) = verify_mantra_sandhi(&p2, "स णो दधातु", Some(r"[।॥;]+"), true);
        assert!(!ok_bad);
    }
}
