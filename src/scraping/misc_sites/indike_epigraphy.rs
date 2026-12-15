//! Rust core for `doc_curation.scraping.misc_sites.indike_epigraphy`.
//!
//! Pure TEI/OCR markup cleanup, native Indic & Tamil span transliteration
//! (using `sanscript` & `sanscript::tamil`), Latin ISO/IAST conversion, metadata
//! extraction, corpus volume splitting, citation parsing, regional-vs-corpus
//! dedup matching, coin legend conversion, and short-inscription collation.

use crate::scraping::misc_sites::indike_builder;
use fancy_regex::Regex as FRegex;
use regex::Regex;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::OnceLock;

const GENERIC_TITLE_STOP: &[&str] = &[
    "inscription", "inscriptions", "stone", "copper", "plate", "plates", "grant", "grants",
    "temple", "from", "with", "time", "slab", "pillar", "rock", "cave", "edict", "edicts",
    "record", "charter", "hero", "memorial", "broken", "fragment", "fragmentary", "statue",
    "image", "pedestal", "wall", "mandapa", "gopura", "shrine", "village", "taluk", "district",
    "saka", "samvat", "year", "reign", "king", "maharaja", "part", "dated", "near", "found",
    "preserved", "museum", "british", "madras", "mysore", "sanskrit", "tamil", "kannada",
    "telugu", "prakrit", "three", "two", "four", "five", "new", "old", "early", "later",
];

const INDIC_LATN_LANGS: &[&str] = &[
    "sa", "pra", "pgd", "pi", "kn", "ta", "te", "ml", "si", "kaw",
    "mr", "hi", "gu", "bn", "or", "pa", "mai", "raj", "as",
    "okz", "omx", "ocm", "pyx", "mnw", "mwr", "kok", "tcy",
];

const DRAVIDIAN_LATN_LANGS: &[&str] = &["kn", "ta", "te", "ml", "tcy", "si"];

const COIN_INDIC_LANGS: &[&str] = &[
    "sa", "pra", "pgd", "pi", "tamil", "ta", "kannada", "kn",
    "telugu", "te", "malayalam", "ml", "sinhala", "si", "mr", "hi", "gu", "bn", "or",
];

const COIN_DRAVIDIAN_LANGS: &[&str] = &[
    "tamil", "ta", "kannada", "kn", "telugu", "te", "malayalam", "ml", "si",
];

fn roman_val(tok: &str) -> Option<i64> {
    match tok.to_lowercase().as_str() {
        "i" => Some(1), "ii" => Some(2), "iii" => Some(3), "iv" => Some(4), "v" => Some(5),
        "vi" => Some(6), "vii" => Some(7), "viii" => Some(8), "ix" => Some(9), "x" => Some(10),
        "xi" => Some(11), "xii" => Some(12), "xiii" => Some(13), "xiv" => Some(14), "xv" => Some(15),
        "xvi" => Some(16), "xvii" => Some(17), "xviii" => Some(18), "xix" => Some(19), "xx" => Some(20),
        "xxi" => Some(21), "xxii" => Some(22), "xxiii" => Some(23), "xxiv" => Some(24), "xxv" => Some(25),
        "xxvi" => Some(26), "xxvii" => Some(27), "xxviii" => Some(28), "xxix" => Some(29), "xxx" => Some(30),
        "xxxi" => Some(31), "xxxii" => Some(32), "xxxiii" => Some(33), "xxxiv" => Some(34), "xxxv" => Some(35),
        "xxxvi" => Some(36), "xxxvii" => Some(37), "xxxviii" => Some(38), "xxxix" => Some(39), "xl" => Some(40),
        _ => None,
    }
}

pub fn clean_epig_markup(text: &str) -> String {
    static RE_HI: OnceLock<Regex> = OnceLock::new();
    static RE_LB: OnceLock<Regex> = OnceLock::new();
    static RE_TAG: OnceLock<Regex> = OnceLock::new();
    static RE_FN1: OnceLock<Regex> = OnceLock::new();
    static RE_FN2: OnceLock<Regex> = OnceLock::new();

    let s = indike_builder::strip_sup(text.trim());
    let s = RE_HI
        .get_or_init(|| Regex::new(r#"(?si)<hi\s+rend="italic"[^>]*>(.*?)</hi>"#).unwrap())
        .replace_all(&s, "*$1*")
        .into_owned();
    let s = RE_LB
        .get_or_init(|| Regex::new(r"(?i)<lb\s*/?>").unwrap())
        .replace_all(&s, "  \n")
        .into_owned();
    let s = RE_TAG
        .get_or_init(|| {
            Regex::new(r"(?i)</?(?:hi|lb|gap|unclear|supplied|del|add|expan|abbr|ex|g|seg|pc|choice|reg|orig|sic|corr|note|details)\b[^>]*>").unwrap()
        })
        .replace_all(&s, "")
        .into_owned();
    let s = s
        .replace("```", "'''")
        .replace("~~~", "---")
        .replace("<script", "&lt;script")
        .replace("javascript:", "javascript&#58;")
        .replace("Â¼", "¼")
        .replace("Â½", "½")
        .replace("Â¾", "¾")
        .replace("Â°", "°")
        .replace(r"\[", "[")
        .replace(r"\]", "]")
        .replace(r"\*", "*");
    let s = RE_FN1
        .get_or_init(|| Regex::new(r"footnote\{([^}]+)\}").unwrap())
        .replace_all(&s, " ($1)")
        .into_owned();
    let s = RE_FN2
        .get_or_init(|| Regex::new(r"footnote\{").unwrap())
        .replace_all(&s, " (")
        .into_owned();
    s.trim().to_string()
}

pub fn fix_deva_hygiene(text: &str) -> String {
    static RE1: OnceLock<Regex> = OnceLock::new();
    static RE2: OnceLock<FRegex> = OnceLock::new();
    static RE3: OnceLock<Regex> = OnceLock::new();

    let d = RE1
        .get_or_init(|| Regex::new(r"्ऽ([अआइईउऊऋएऐओऔ])").unwrap())
        .replace_all(text, "् $1")
        .into_owned();
    let d = RE2
        .get_or_init(|| FRegex::new(r"([अ-ह्ा-ौ])ऽ(?=[\s.,।॥)\]]|$)").unwrap())
        .replace_all(&d, "$1’")
        .into_owned();
    RE3.get_or_init(|| Regex::new(r"ऽ([अआइईउऊऋएऐओऔ])").unwrap())
        .replace_all(&d, "’ $1")
        .into_owned()
}

pub fn transliterate_native_spans(text: &str) -> String {
    static SPANS: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
    static RE_TAMIL: OnceLock<Regex> = OnceLock::new();

    let spans = SPANS.get_or_init(|| {
        vec![
            (Regex::new(r"[\u{0C80}-\u{0CFF}]+(?:[\s\u{0C80}-\u{0CFF}]+)*").unwrap(), "kannada"),
            (Regex::new(r"[\u{0C00}-\u{0C7F}]+(?:[\s\u{0C00}-\u{0C7F}]+)*").unwrap(), "telugu"),
            (Regex::new(r"[\u{0D00}-\u{0D7F}]+(?:[\s\u{0D00}-\u{0D7F}]+)*").unwrap(), "malayalam"),
            (Regex::new(r"[\u{0A80}-\u{0AFF}]+(?:[\s\u{0A80}-\u{0AFF}]+)*").unwrap(), "gujarati"),
            (Regex::new(r"[\u{0980}-\u{09FF}]+(?:[\s\u{0980}-\u{09FF}]+)*").unwrap(), "bengali"),
            (Regex::new(r"[\u{0B00}-\u{0B7F}]+(?:[\s\u{0B00}-\u{0B7F}]+)*").unwrap(), "oriya"),
            (Regex::new(r"[\u{0A00}-\u{0A7F}]+(?:[\s\u{0A00}-\u{0A7F}]+)*").unwrap(), "gurmukhi"),
            (Regex::new(r"[\u{0D80}-\u{0DFF}]+(?:[\s\u{0D80}-\u{0DFF}]+)*").unwrap(), "sinhala"),
            (Regex::new(r"[\u{11000}-\u{1107F}]+(?:[\s\u{11000}-\u{1107F}]+)*").unwrap(), "brahmi"),
            (Regex::new(r"[\u{11300}-\u{1137F}]+(?:[\s\u{11300}-\u{1137F}]+)*").unwrap(), "grantha"),
        ]
    });
    let re_tamil = RE_TAMIL
        .get_or_init(|| Regex::new(r"[\u{0B80}-\u{0BFF}]+(?:[\s\u{0B80}-\u{0BFF}]+)*").unwrap());

    let mut out = text.to_string();
    for (rx, scheme) in spans {
        if rx.is_match(&out) {
            out = rx
                .replace_all(&out, |caps: &regex::Captures| {
                    sanscript::transliterate_named(&caps[0], scheme, "devanagari")
                        .unwrap_or_else(|| caps[0].to_string())
                })
                .into_owned();
        }
    }
    if re_tamil.is_match(&out) {
        out = re_tamil
            .replace_all(&out, |caps: &regex::Captures| {
                sanscript::tamil::transliterate_tamil(&caps[0], "devanagari")
                    .unwrap_or_else(|_| caps[0].to_string())
            })
            .into_owned();
    }
    out
}

pub fn latin_indic_to_deva(text: &str, dravidian: bool) -> String {
    let mut s = text
        .replace('ï', "i")
        .replace('ü', "u")
        .replace("[||*]", "॥")
        .replace("[|*]", "।");
    let d = if dravidian {
        s = s.replace('ṃ', "ṁ").replace('Ṃ', "Ṁ");
        sanscript::transliterate(&s.to_lowercase(), sanscript::Scheme::Iso15919, sanscript::Scheme::Devanagari)
    } else {
        s = s
            .replace('ē', "e")
            .replace('ō', "o")
            .replace('Ē', "E")
            .replace('Ō', "O")
            .replace('ṁ', "ṃ")
            .replace('Ṁ', "Ṃ");
        sanscript::transliterate(&s.to_lowercase(), sanscript::Scheme::Iast, sanscript::Scheme::Devanagari)
    };
    fix_deva_hygiene(&d)
}

fn re_iast_diac() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[āīūṛṝḷḹēōṃṁḥṅñṭḍṇśṣṟḻṉĀĪŪṚḸĒŌṂṀḤṄÑṬḌṆŚṢ]").unwrap())
}

fn re_non_indic_hint() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"(?i)\b(?:the|and|with|from|this|that|which|plate|inscription|copper|stone|temple|king|year|lines?|side|obverse|reverse)\b").unwrap()
    })
}

fn re_deva_any() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[\u{0900}-\u{097F}]").unwrap())
}

pub fn convert_inscription_text(text: &str, lang: &str, script: &str) -> (String, bool) {
    let cleaned = clean_epig_markup(text);
    if cleaned.is_empty() {
        return (String::new(), false);
    }
    let is_drav = DRAVIDIAN_LATN_LANGS.contains(&lang);
    let is_indic_latn = INDIC_LATN_LANGS.contains(&lang);

    let span_conv = transliterate_native_spans(&cleaned);
    if span_conv != cleaned {
        if is_indic_latn && re_iast_diac().is_match(&span_conv) && !re_non_indic_hint().is_match(&span_conv) {
            return (latin_indic_to_deva(&span_conv, is_drav), true);
        }
        return (fix_deva_hygiene(&span_conv), true);
    }

    if script == "Deva" || re_deva_any().is_match(&cleaned) {
        return (fix_deva_hygiene(&cleaned), false);
    }

    if script == "Latn" {
        if is_indic_latn {
            let mut out_lines = Vec::new();
            let mut did = false;
            for ln in cleaned.split('\n') {
                let s = ln.trim();
                if s.is_empty() {
                    out_lines.push(String::new());
                } else if re_non_indic_hint().is_match(s) && !re_iast_diac().is_match(s) {
                    out_lines.push(s.to_string());
                } else {
                    out_lines.push(latin_indic_to_deva(s, is_drav));
                    did = true;
                }
            }
            return (out_lines.join("\n"), did);
        }
        if lang == "und" && re_iast_diac().is_match(&cleaned) && !re_non_indic_hint().is_match(&cleaned) {
            return (latin_indic_to_deva(&cleaned, false), true);
        }
    }

    (fix_deva_hygiene(&cleaned), false)
}

pub fn extract_metadata(
    title: &str,
    body_sample: &str,
    default_region: &str,
    corpus_label: &str,
) -> HashMap<String, Vec<String>> {
    static REGION_PATS: OnceLock<Vec<(&'static str, Regex)>> = OnceLock::new();
    static DATE_PATS: OnceLock<Vec<Regex>> = OnceLock::new();
    static DYNASTY_PATS: OnceLock<Vec<(&'static str, Regex)>> = OnceLock::new();
    static OF_PERSON_RE: OnceLock<Regex> = OnceLock::new();

    let region_pats = REGION_PATS.get_or_init(|| vec![
        ("Tamil Nadu", Regex::new(r"(?i)\b(?:Tanjore|Thanjavur|Madurai|Kanchi|Kanchipuram|Chingleput|Tinnevelly|Tirunelveli|Trichinopoly|Tiruchirappalli|Coimbatore|Salem|Arcot|Chidambaram|Srirangam|Pudukkottai|Ramnad|Tiruvannamalai|Kumbakonam|Tiruvarur|Mamallapuram|Tamil)\b").unwrap()),
        ("Karnataka", Regex::new(r"(?i)\b(?:Mysore|Mysuru|Belur|Halebidu|Sravana.?Belgola|Hassan|Shimoga|Bellary|Dharwar|Dharwad|Bijapur|Badami|Aihole|Pattadakal|Kolar|Tumkur|Mandya|Coorg|Kodagu|Banavasi|Talakad|Hampi|Vijayanagara|Kannada|Karnatak)\b").unwrap()),
        ("Andhra Pradesh & Telangana", Regex::new(r"(?i)\b(?:Guntur|Krishna|Godavari|Nellore|Kurnool|Cuddapah|Kadapa|Anantapur|Chittoor|Tirupati|Srikakulam|Visakhapatnam|Warangal|Nalgonda|Amaravati|Nagarjunakonda|Draksharama|Simhachalam|Telugu|Vengi)\b").unwrap()),
        ("Kerala", Regex::new(r"(?i)\b(?:Travancore|Trivandrum|Thiruvananthapuram|Cochin|Malabar|Kollam|Quilon|Kanyakumari|Suchindram|Padmanabhapuram|Malayalam|Kerala)\b").unwrap()),
        ("Maharashtra", Regex::new(r"(?i)\b(?:Maharashtra|Poona|Pune|Nasik|Nashik|Ajanta|Ellora|Kanheri|Karle|Karli|Bedsa|Bhaja|Junnar|Kolhapur|Satara|Sholapur|Aurangabad|Paithan|Thana|Konkan|Vidarbha|Berar|Nagpur|Marathi)\b").unwrap()),
        ("Gujarat", Regex::new(r"(?i)\b(?:Gujarat|Kathiawar|Saurashtra|Valabhi|Junagadh|Girnar|Broach|Bharuch|Baroda|Vadodara|Surat|Cambay|Dabhoi|Patan|Kutch|Kachchh|Somnath)\b").unwrap()),
        ("Rajasthan", Regex::new(r"(?i)\b(?:Rajasthan|Rajputana|Mewar|Marwar|Chitor|Chittor|Udaipur|Jodhpur|Jaipur|Ajmer|Mount Abu|Abu|Bikaner|Jaisalmer|Bundi|Kotah|Kota|Sirohi|Alwar|Bharatpur)\b").unwrap()),
        ("Madhya Pradesh & Chhattisgarh", Regex::new(r"(?i)\b(?:Malwa|Ujjain|Sanchi|Bharhut|Khajuraho|Gwalior|Vidisha|Bhilsa|Eran|Mandasor|Dhar|Mandu|Rewa|Jabalpur|Tripuri|Bilaspur|Ratnapur|Raipur|Bastar|Dantewara|Central Provinces|Bundelkhand|Baghelkhand)\b").unwrap()),
        ("Uttar Pradesh", Regex::new(r"(?i)\b(?:Mathura|Allahabad|Prayag|Benares|Banaras|Varanasi|Sarnath|Kausambi|Kanauj|Kannauj|Ayodhya|Lucknow|Agra|Jhansi|Deogarh|Bhitari|Kasia|Kushinagar|Sravasti|Jaunpur|Garhwa)\b").unwrap()),
        ("Bihar & Jharkhand", Regex::new(r"(?i)\b(?:Magadha|Patna|Pataliputra|Gaya|Bodh.?Gaya|Nalanda|Rajgir|Barabar|Nagarjuni|Vaishali|Champaran|Bhagalpur|Monghyr|Munger|Shahabad|Bihar)\b").unwrap()),
        ("Bengal", Regex::new(r"(?i)\b(?:Bengal|Gauda|Vanga|Pundravardhana|Dinajpur|Rajshahi|Dacca|Dhaka|Burdwan|Birbhum|Midnapore|Chittagong|Sylhet|Comilla|Tippera|Nadia|Murshidabad)\b").unwrap()),
        ("Odisha", Regex::new(r"(?i)\b(?:Orissa|Odisha|Kalinga|Bhubaneswar|Puri|Konark|Cuttack|Ganjam|Jaugada|Dhauli|Udayagiri|Khandagiri|Mayurbhanj|Sambalpur)\b").unwrap()),
        ("Assam", Regex::new(r"(?i)\b(?:Assam|Kamarupa|Pragjyotisha|Guwahati|Gauhati|Tezpur|Sibsagar|Nowgong)\b").unwrap()),
        ("Northwest & Kashmir", Regex::new(r"(?i)\b(?:Gandhara|Taxila|Peshawar|Shahbazgarhi|Mansehra|Swat|Kashmir|Srinagar|Chamba|Kangra|Baijnath|Punjab|Lahore|Multan|Sindh|Sind)\b").unwrap()),
        ("Nepal", Regex::new(r"(?i)\b(?:Nepal|Kathmandu|Patan|Bhatgaon|Lumbini|Rummindei|Nigliva)\b").unwrap()),
        ("Sri Lanka", Regex::new(r"(?i)\b(?:Ceylon|Lanka|Anuradhapura|Polonnaruva|Polonnaruwa|Sigiriya|Mihintale|Dambulla|Vessagiri|Ritigala|Jetavanarama|Kandy|Galle)\b").unwrap()),
        ("Myanmar", Regex::new(r"(?i)\b(?:Burma|Myanmar|Pagan|Pegu|Prome|Arakan|Mon|Pyu|Talaing)\b").unwrap()),
        ("Southeast Asia", Regex::new(r"(?i)\b(?:Cambodia|Khmer|Angkor|Champa|Java|Sumatra|Bali|Borneo|Malay|Siam|Thailand)\b").unwrap()),
    ]);
    let date_pats = DATE_PATS.get_or_init(|| vec![
        Regex::new(r"\b(?:A\.?\s*D\.?\s*(\d{3,4}(?:[-–]\d{2,4})?)|(\d{3,4})\s*A\.?\s*D\.?)\b").unwrap(),
        Regex::new(r"\b(?:B\.?\s*C\.?\s*(\d{2,4})|(\d{2,4})\s*B\.?\s*C\.?)\b").unwrap(),
        Regex::new(r"(?i)\b([SŚ]aka(?:\s+year|\s+Sa[mṃ]vat)?\s+\d{3,4})\b").unwrap(),
        Regex::new(r"(?i)\b((?:Vikrama|V\.?\s*S\.?|Sa[mṃ]vat|Sa[mṃ]\.?)\s+\d{3,4})\b").unwrap(),
        Regex::new(r"(?i)\b((?:Gupta|Valabh[iī]|Chedi|Kalachuri|Kollam|Har[sṣ]a)\s+(?:year|era|Sa[mṃ]vat)?\s*\d{2,4})\b").unwrap(),
    ]);
    let dynasty_pats = DYNASTY_PATS.get_or_init(|| vec![
        ("Aśoka", Regex::new(r"(?i)\bA[sś][oōô]ka\b").unwrap()),
        ("Maurya", Regex::new(r"(?i)\bMaurya\b").unwrap()),
        ("Sātavāhana", Regex::new(r"(?i)\bS[aā]tav[aā]hana\b|\bGautam[iī]putra\b").unwrap()),
        ("Kuṣāṇa", Regex::new(r"(?i)\bKu[sṣ][aā][nṇ]a\b|\bKani[sṣ]h?ka\b|\bHuvi[sṣ]h?ka\b").unwrap()),
        ("Gupta", Regex::new(r"\b(?:Samudra|Chandra|Kum[aā]ra|Skanda|Budha|Vi[sṣ][nṇ]u)?[Gg]upta\b").unwrap()),
        ("Vākāṭaka", Regex::new(r"(?i)\bV[aā]k[aā][tṭ]aka\b|\bPravarasena\b").unwrap()),
        ("Harṣa", Regex::new(r"\bHar[sṣ]h?a(?:vardhana)?\b").unwrap()),
        ("Pallava", Regex::new(r"(?i)\bPallava\b|\bMahendravarman\b|\bNarasimhavarman\b|\bNandivarman\b").unwrap()),
        ("Chola", Regex::new(r"(?i)\bCh[oōô][lḷ]a\b|\bC[oō][lḷ]a\b|\bR[aā]jar[aā]ja\b|\bR[aā]jendra\b|\bKulottu[nṅ]ga\b|\bPar[aā]ntaka\b").unwrap()),
        ("Pāṇḍya", Regex::new(r"(?i)\bP[aā][nṇ][dḍ]ya\b|\bJa[tṭ][aā]varman\b|\bM[aā][rṟ]avarman\b").unwrap()),
        ("Chera", Regex::new(r"(?i)\bChera\b|\bKula[sś]ekhara\b|\bRavi.?varman\b").unwrap()),
        ("Chālukya", Regex::new(r"(?i)\bCh[aā]lukya\b|\bC[aā]lukya\b|\bPulake[sś]in\b|\bVikram[aā]ditya\b|\bSome[sś]vara\b").unwrap()),
        ("Rāṣṭrakūṭa", Regex::new(r"(?i)\bR[aā][sṣ][tṭ]rak[uū][tṭ]a\b|\bAmoghavar[sṣ]a\b|\bGovinda\b|\bDhruva\b").unwrap()),
        ("Hoysaḷa", Regex::new(r"(?i)\bHoysa[lḷ]a\b|\bVi[sṣ][nṇ]uvardhana\b|\bBall[aā][lḷ]a\b").unwrap()),
        ("Vijayanagara", Regex::new(r"(?i)\bVijayanagara\b|\bK[rṛ][sṣ][nṇ]adevar[aā]ya\b|\bHarihara\b|\bBukka\b|\bDevar[aā]ya\b|\bAchyutar[aā]ya\b|\bSad[aā][sś]ivar[aā]ya\b").unwrap()),
        ("Kadamba", Regex::new(r"(?i)\bKadamba\b|\bMay[uū]ra[sś]arman\b").unwrap()),
        ("Gaṅga", Regex::new(r"(?i)\bGa[nṅ]ga\b|\bAnantavarman\b|\bSatyav[aā]kya\b|\bN[iī]tim[aā]rga\b").unwrap()),
        ("Kākatiya", Regex::new(r"(?i)\bK[aā]kat[iī]ya\b|\bGa[nṇ]apatideva\b|\bRudramadev[iī]\b").unwrap()),
        ("Yādava", Regex::new(r"(?i)\bY[aā]dava\b|\bSi[mṃ]gha[nṇ]a\b|\bR[aā]machandra\b").unwrap()),
        ("Kalachuri", Regex::new(r"(?i)\bKalachuri\b|\bKalacuri\b|\bKalacurya\b|\bChedi\b|\bJ[aā]jalladeva\b|\bRatnadeva\b|\bP[rṛ]ithv[iī]deva\b").unwrap()),
        ("Paramāra", Regex::new(r"(?i)\bParam[aā]ra\b|\bBhojadeva\b|\bUday[aā]ditya\b").unwrap()),
        ("Chandella", Regex::new(r"(?i)\bChandella\b|\bCandella\b|\bDha[nṅ]ga\b|\bYa[sś]ovarman\b|\bParamardin\b").unwrap()),
        ("Pratīhāra", Regex::new(r"(?i)\bPrat[iī]h[aā]ra\b|\bN[aā]gabha[tṭ]a\b|\bMihira.?Bhoja\b|\bMahendrap[aā]la\b").unwrap()),
        ("Gāhaḍavāla", Regex::new(r"(?i)\bG[aā]ha[dḍ]av[aā]la\b|\bGovindachandra\b|\bJayachandra\b").unwrap()),
        ("Chāhamāna", Regex::new(r"(?i)\bCh[aā]ham[aā]na\b|\bChauh[aā]n\b|\bVigrahar[aā]ja\b").unwrap()),
        ("Pāla", Regex::new(r"\bDharmap[aā]la\b|\bDevap[aā]la\b|\bMah[iī]p[aā]la\b|\bN[aā]r[aā]ya[nṇ]ap[aā]la\b|\bP[aā]la\b").unwrap()),
        ("Sena", Regex::new(r"\bVijayasena\b|\bBall[aā]lasena\b|\bLak[sṣ]ma[nṇ]asena\b").unwrap()),
        ("Śilāhāra", Regex::new(r"(?i)\b[SŚ]il[aā]h[aā]ra\b").unwrap()),
        ("Maitraka", Regex::new(r"(?i)\bMaitraka\b|\bDhruvasena\b|\b[SŚ][iī]l[aā]ditya\b").unwrap()),
        ("Kassapa", Regex::new(r"(?i)\bKassapa\b").unwrap()),
        ("Mahinda", Regex::new(r"(?i)\bMahinda\b").unwrap()),
        ("Parākramabāhu", Regex::new(r"(?i)\bPar[aā]kramab[aā]hu\b").unwrap()),
        ("Niśśaṅkamalla", Regex::new(r"(?i)\bNi[sś][sś]a[nṅ]ka.?[Mm]alla\b").unwrap()),
    ]);
    let of_person_re = OF_PERSON_RE.get_or_init(|| {
        Regex::new(r"\bof\s+(?:the\s+(?:reign|time)\s+of\s+)?(?:(?:King|Mah[aā]r[aā]ja(?:dhir[aā]ja)?|R[aā]ja|Emperor|Queen|Chola|Pallava|Pandya|Chalukya|Rashtrakuta|Hoysala|Ganga|Kadamba|Yadava|Kalachuri|Paramara|Chandella|Saka|Kshatrapa|Ruler)\s+)?([A-ZĀĪŪŚṢṬḌṆ][A-Za-zĀ-ž\-']+(?:\s+[A-ZĀĪŪŚṢṬḌṆ][A-Za-zĀ-ž\-']+){0,2})").unwrap()
    });

    let sample: String = body_sample.chars().take(1500).collect();
    let blob = format!("{title}\n{sample}");
    let mut regions: Vec<String> = region_pats
        .iter()
        .filter(|(_, rx)| rx.is_match(&blob))
        .map(|(n, _)| (*n).to_string())
        .collect();
    if regions.is_empty() && !default_region.is_empty() {
        regions.push(default_region.to_string());
    }

    let mut dates = Vec::new();
    for rx in date_pats {
        for m in rx.find_iter(&blob) {
            let val = m.as_str().trim().to_string();
            if !dates.contains(&val) {
                dates.push(val);
            }
            if dates.len() >= 3 {
                break;
            }
        }
    }

    let mut people: Vec<String> = dynasty_pats
        .iter()
        .filter(|(_, rx)| rx.is_match(&blob))
        .map(|(n, _)| (*n).to_string())
        .collect();
    for cap in of_person_re.captures_iter(title) {
        let cand = cap[1].trim().to_string();
        if cand.chars().count() >= 4
            && !GENERIC_TITLE_STOP.contains(&cand.to_lowercase().as_str())
            && !people.contains(&cand)
        {
            people.push(cand);
        }
    }

    let mut tags = Vec::new();
    let mut seen = HashSet::new();
    let mut candidates = vec![corpus_label.to_string()];
    candidates.extend(regions.iter().take(2).cloned());
    candidates.extend(people.iter().take(4).cloned());
    for t in candidates {
        let tl = t.to_lowercase();
        if !t.is_empty() && seen.insert(tl) {
            tags.push(t);
        }
    }
    let mut out = HashMap::new();
    out.insert("regions".to_string(), regions.into_iter().take(3).collect());
    out.insert("dates".to_string(), dates.into_iter().take(3).collect());
    out.insert("people".to_string(), people.into_iter().take(6).collect());
    out.insert("tags".to_string(), tags.into_iter().take(8).collect());
    out
}

pub fn split_corpus_volume_passages(
    passages: &[Value],
    vol_title: &str,
) -> Vec<(Option<String>, String, String)> {
    static RE_TOC: OnceLock<Regex> = OnceLock::new();
    static RE_TOC_TRAIL: OnceLock<Regex> = OnceLock::new();
    static RE_HDR: OnceLock<Regex> = OnceLock::new();
    static RE_NUM: OnceLock<Regex> = OnceLock::new();
    static RE_BAD_REST: OnceLock<Regex> = OnceLock::new();

    let re_toc = RE_TOC.get_or_init(|| {
        Regex::new(r"^\s*(?:No\.?\s*)?(\d+)\.\s+([A-ZĀĪŪŚṢṬḌṆ][^\n]{6,140}?)(?:\s*[.\s]{2,}|\s+)(\d{1,4})(?:\s*[-–,]\s*\d{1,4})?\s*$").unwrap()
    });
    let re_toc_trail = RE_TOC_TRAIL.get_or_init(|| Regex::new(r"\s*\.{2,}\s*$").unwrap());
    let re_hdr = RE_HDR.get_or_init(|| {
        Regex::new(r"(?i)^\s*(?:\*{1,2})?(?:No\.?\s*(\d+[A-Za-z]?)\s*[.—–:\-]\s*(.*)|No\.?\s*(\d+[A-Za-z]?)\s*\.?\s*$|INSCRIPTION\s+No\.?\s*(\d+[A-Za-z]?)\s*[.—–:\-]?\s*(.*))").unwrap()
    });
    let re_num = RE_NUM.get_or_init(|| Regex::new(r"^(\d+)").unwrap());
    let re_bad_rest = RE_BAD_REST
        .get_or_init(|| Regex::new(r"(?i)^(?:and|see|of|in|p\.|pp\.|pl\.|vol\.)").unwrap());

    fn passage_text(p: &Value) -> &str {
        p.get("text").and_then(|v| v.as_str()).unwrap_or("")
    }
    fn passage_loc(p: &Value) -> String {
        match p.get("loc") {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Number(n)) => n.to_string(),
            _ => String::new(),
        }
    }

    let mut toc_by_no: HashMap<usize, (String, usize)> = HashMap::new();
    let mut toc_by_page: BTreeMap<usize, (usize, String)> = BTreeMap::new();
    for x in passages.iter().take(25) {
        for ln in passage_text(x).split('\n') {
            if let Some(cap) = re_toc.captures(ln.trim()) {
                let n: usize = cap[1].parse().unwrap_or(0);
                let t = re_toc_trail
                    .replace(&cap[2], "")
                    .trim_matches(|c: char| " .—–-".contains(c))
                    .to_string();
                let pg: usize = cap[3].parse().unwrap_or(0);
                if (1..=1500).contains(&n) && (1..=2000).contains(&pg) && !toc_by_no.contains_key(&n) {
                    toc_by_no.insert(n, (t.clone(), pg));
                    toc_by_page.entry(pg).or_insert((n, t));
                }
            }
        }
    }

    let mut splits: Vec<(usize, usize, String, String)> = Vec::new();
    let mut last_n = 0usize;
    let start_idx = 6usize.min(passages.len() / 5);
    for (pidx, p) in passages.iter().enumerate().skip(start_idx) {
        let lines: Vec<&str> = passage_text(p).split('\n').collect();
        for (lidx, ln) in lines.iter().enumerate() {
            let s = ln.trim();
            if s.is_empty() || s.chars().count() > 160 {
                continue;
            }
            let Some(cap) = re_hdr.captures(s) else {
                continue;
            };
            let no_str = cap
                .get(1)
                .or_else(|| cap.get(3))
                .or_else(|| cap.get(4))
                .map(|m| m.as_str().trim())
                .unwrap_or("");
            let mut rest = cap
                .get(2)
                .or_else(|| cap.get(5))
                .map(|m| m.as_str().trim_matches(|c: char| " *._—–-".contains(c)).to_string())
                .unwrap_or_default();
            let Some(ncap) = re_num.captures(no_str) else {
                continue;
            };
            if re_bad_rest.is_match(&rest) {
                continue;
            }
            let n: usize = ncap[1].parse().unwrap_or(0);
            if n == 0 || n > 2000 {
                continue;
            }
            if last_n == 0 && n > 25 {
                continue;
            }
            if last_n > 0 && (n <= last_n || (n - last_n) > 30) {
                continue;
            }
            if rest.is_empty() {
                if let Some((t, _)) = toc_by_no.get(&n) {
                    rest = t.clone();
                } else if lidx + 1 < lines.len() && !lines[lidx + 1].trim().is_empty() {
                    rest = lines[lidx + 1].trim().chars().take(100).collect();
                }
            }
            let final_title = if rest.is_empty() {
                format!("Inscription No. {no_str}")
            } else {
                rest
            };
            splits.push((pidx, lidx, no_str.to_string(), final_title));
            last_n = n;
        }
    }

    if splits.len() >= 3 {
        let mut out = Vec::new();
        let (fp_idx, fl_idx) = (splits[0].0, splits[0].1);
        let mut front: Vec<String> = (0..fp_idx)
            .map(|i| passage_text(&passages[i]).to_string())
            .collect();
        let pre_lines: Vec<&str> = passage_text(&passages[fp_idx])
            .split('\n')
            .take(fl_idx)
            .collect();
        if !pre_lines.is_empty() {
            front.push(pre_lines.join("\n"));
        }
        let front_txt: String = front
            .iter()
            .map(|c| c.trim())
            .filter(|c| !c.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n");
        if !front_txt.is_empty() {
            out.push((None, format!("00 Frontmatter — {vol_title}"), front_txt));
        }
        for (s_i, (pidx, lidx, no_str, title)) in splits.iter().enumerate() {
            let (npidx, nlidx) = if s_i + 1 < splits.len() {
                (splits[s_i + 1].0, splits[s_i + 1].1)
            } else {
                (passages.len(), 0)
            };
            let first_lines: Vec<&str> = passage_text(&passages[*pidx]).split('\n').collect();
            let mut chunks: Vec<String> = Vec::new();
            if *pidx == npidx {
                chunks.push(first_lines[*lidx..nlidx].join("\n"));
            } else {
                chunks.push(first_lines[*lidx..].join("\n"));
                for p_item in passages.iter().take(npidx).skip(*pidx + 1) {
                    chunks.push(passage_text(p_item).to_string());
                }
                if npidx < passages.len() && nlidx > 0 {
                    let next_lines: Vec<&str> =
                        passage_text(&passages[npidx]).split('\n').take(nlidx).collect();
                    chunks.push(next_lines.join("\n"));
                }
            }
            let body: String = chunks
                .iter()
                .map(|c| c.trim())
                .filter(|c| !c.is_empty())
                .collect::<Vec<_>>()
                .join("\n\n");
            if !body.is_empty() {
                out.push((Some(no_str.clone()), format!("No. {no_str} — {title}"), body));
            }
        }
        return out;
    }

    if toc_by_page.len() >= 3 {
        let mut loc_to_idx: HashMap<usize, usize> = HashMap::new();
        for (idx, x) in passages.iter().enumerate() {
            let loc_s = passage_loc(x);
            let first = loc_s.split('.').next().unwrap_or("");
            if !first.is_empty() && first.chars().all(|c| c.is_ascii_digit()) {
                if let Ok(pg) = first.parse::<usize>() {
                    loc_to_idx.entry(pg).or_insert(idx);
                }
            }
        }
        let mut best_pts: Vec<(usize, String, String)> = Vec::new();
        for off in 0..25 {
            let mut pts = Vec::new();
            for (&pg, (n, t)) in &toc_by_page {
                if let Some(&idx) = loc_to_idx.get(&(pg + off)) {
                    pts.push((idx, n.to_string(), t.clone()));
                }
            }
            if pts.len() > best_pts.len() {
                best_pts = pts;
            }
        }
        best_pts.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut mono_pts = Vec::new();
        let mut prev_i: Option<usize> = None;
        for (pi, n_s, t) in best_pts {
            if prev_i.map(|p| pi > p).unwrap_or(true) {
                mono_pts.push((pi, n_s, t));
                prev_i = Some(pi);
            }
        }
        if mono_pts.len() >= 3 {
            let mut out = Vec::new();
            if mono_pts[0].0 > 0 {
                let ft: String = passages[..mono_pts[0].0]
                    .iter()
                    .map(|p| passage_text(p).trim())
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n\n");
                if !ft.is_empty() {
                    out.push((None, format!("00 Frontmatter — {vol_title}"), ft));
                }
            }
            for (idx, (pi, n_s, t)) in mono_pts.iter().enumerate() {
                let nxt_pi = if idx + 1 < mono_pts.len() {
                    mono_pts[idx + 1].0
                } else {
                    passages.len()
                };
                let body: String = passages[*pi..nxt_pi]
                    .iter()
                    .map(|p| passage_text(p).trim())
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n\n");
                if !body.is_empty() {
                    out.push((Some(n_s.clone()), format!("No. {n_s} — {t}"), body));
                }
            }
            return out;
        }
    }

    let mut out = Vec::new();
    for (c_0, sub) in passages.chunks(25).enumerate() {
        let c_i = c_0 + 1;
        let i = c_0 * 25;
        let lo = {
            let l = passage_loc(&sub[0]);
            if l.is_empty() { (i + 1).to_string() } else { l }
        };
        let hi = {
            let l = passage_loc(&sub[sub.len() - 1]);
            if l.is_empty() { (i + sub.len()).to_string() } else { l }
        };
        let body: String = sub
            .iter()
            .map(|p| passage_text(p).trim())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n");
        if !body.is_empty() {
            out.push((
                None,
                format!("Part {c_i:02} (pp. {lo}–{hi}) — {vol_title}"),
                body,
            ));
        }
    }
    out
}

pub fn proper_noun_tokens(text: &str) -> HashSet<String> {
    static RE_NONAZ: OnceLock<Regex> = OnceLock::new();
    static RE_TOK: OnceLock<Regex> = OnceLock::new();

    let folded = indike_builder::ascii_fold_str(&text.to_lowercase());
    let clean = RE_NONAZ
        .get_or_init(|| Regex::new(r"[^a-z\s]").unwrap())
        .replace_all(&folded, " ");
    RE_TOK
        .get_or_init(|| Regex::new(r"[a-z]{4,}").unwrap())
        .find_iter(&clean)
        .map(|m| m.as_str().to_string())
        .filter(|tok| !GENERIC_TITLE_STOP.contains(&tok.as_str()))
        .collect()
}

pub fn parse_corpus_citation(blob: &str) -> Vec<(String, i64, String)> {
    static CITE_RES: OnceLock<Vec<(&'static str, Regex)>> = OnceLock::new();
    let cite_res = CITE_RES.get_or_init(|| vec![
        ("ei", Regex::new(r"(?i)(?:Epigraphia\s+Indica|E\.?\s*I\.?)\s*,?\s*(?:Vol\.?\s*)?(\d+|[IVXL]{1,6})\b(?:[^.\n]{0,40}?(?:No\.?|Art(?:icle)?\.?)\s*(\d+[A-Za-z]?))?").unwrap()),
        ("sii", Regex::new(r"(?i)(?:South\s+Indian\s+Inscriptions|S\.?\s*I\.?\s*I\.?)\s*,?\s*(?:Vol\.?\s*)?(\d+|[IVXL]{1,6})\b(?:[^.\n]{0,40}?No\.?\s*(\d+[A-Za-z]?))?").unwrap()),
        ("cii", Regex::new(r"(?i)(?:Corpus\s+Inscriptionum\s+Indicarum|C\.?\s*I\.?\s*I\.?)\s*,?\s*(?:Vol\.?\s*)?(\d+|[IVXL]{1,5})\b(?:[^.\n]{0,40}?No\.?\s*(\d+[A-Za-z]?))?").unwrap()),
        ("ec", Regex::new(r"(?i)(?:Epigraphia\s+Carnatica|E\.?\s*C\.?)\s*,?\s*(?:Vol\.?\s*)?(\d+|[IVXL]{1,5})\b(?:[^.\n]{0,40}?(?:No\.?\s*|(?:\b[A-Za-z]{2,4}\s+))(\d+[A-Za-z]?))?").unwrap()),
        ("ez", Regex::new(r"(?i)(?:Epigraphia\s+Zeylanica|E\.?\s*Z\.?)\s*,?\s*(?:Vol\.?\s*)?(\d+|[IVXL]{1,4})\b(?:[^.\n]{0,40}?No\.?\s*(\d+[A-Za-z]?))?").unwrap()),
        ("ia", Regex::new(r"(?i)(?:Indian\s+Antiquary|I\.?\s*A\.?)\s*,?\s*(?:Vol\.?\s*)?(\d+|[IVXL]{1,6})\b(?:[^.\n]{0,40}?No\.?\s*(\d+[A-Za-z]?))?").unwrap()),
        ("tas", Regex::new(r"(?i)(?:Travancore\s+Archaeological\s+Series|T\.?\s*A\.?\s*S\.?)\s*,?\s*(?:Vol\.?\s*)?(\d+|[IVXL]{1,5})\b(?:[^.\n]{0,40}?No\.?\s*(\d+[A-Za-z]?))?").unwrap()),
    ]);
    let mut out = Vec::new();
    for (ccode, rx) in cite_res {
        let Some(cap) = rx.captures(blob) else {
            continue;
        };
        let tok = &cap[1];
        let vi = if tok.chars().all(|c| c.is_ascii_digit()) {
            tok.parse::<i64>().ok()
        } else {
            roman_val(tok)
        };
        if let Some(v) = vi.filter(|&x| x != 0) {
            let no_s = cap.get(2).map(|m| m.as_str().to_lowercase()).unwrap_or_default();
            out.push(((*ccode).to_string(), v, no_s));
        }
    }
    out
}

pub fn match_regional_to_corpus(
    rtitle: &str,
    rbody: &str,
    cite_blob: &str,
    by_key: &HashMap<(String, i64, String), Value>,
    by_vol: &HashMap<(String, i64), Vec<Value>>,
) -> Option<Value> {
    let rtoks = proper_noun_tokens(rtitle);
    let mut rb_norm: Option<String> = None;

    let contain = |a: &str, b: &str| -> f64 {
        if a.chars().count() < 40 || b.chars().count() < 40 {
            return 0.0;
        }
        let g1 = indike_builder::char_ngrams(a, 5);
        let g2 = indike_builder::char_ngrams(b, 5);
        if g1.is_empty() || g2.is_empty() {
            return 0.0;
        }
        let ov = g1.iter().filter(|g| g2.contains(*g)).count();
        ov as f64 / g1.len().min(g2.len()) as f64
    };
    let rec_tokens = |v: &Value| -> HashSet<String> {
        v.get("tokens")
            .and_then(|t| t.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    };
    fn rec_body_norm(v: &Value) -> &str {
        v.get("body_norm").and_then(|x| x.as_str()).unwrap_or("")
    }

    for (ccode, vi, no_s) in parse_corpus_citation(cite_blob) {
        if !no_s.is_empty() {
            if let Some(cand) = by_key.get(&(ccode.clone(), vi, no_s.clone())) {
                let ctoks = rec_tokens(cand);
                if rtoks.iter().any(|t| ctoks.contains(t)) {
                    return Some(cand.clone());
                }
                let rb = rb_norm.get_or_insert_with(|| {
                    let s: String = rbody.chars().take(3000).collect();
                    indike_builder::norm_sa_ascii(&s)
                });
                if contain(rb, rec_body_norm(cand)) >= 0.30 {
                    return Some(cand.clone());
                }
            }
        }
        if let Some(cands) = by_vol.get(&(ccode, vi)) {
            if rtoks.len() >= 2 {
                let mut best_c: Option<&Value> = None;
                let mut best_ov = 0usize;
                for c in cands {
                    let ctoks = rec_tokens(c);
                    let ov = rtoks.iter().filter(|t| ctoks.contains(*t)).count();
                    let denom = rtoks.len().min(ctoks.len());
                    if ov >= 2 && denom > 0 && (ov as f64 / denom as f64) >= 0.75 && ov > best_ov {
                        best_ov = ov;
                        best_c = Some(c);
                    }
                }
                if let Some(bc) = best_c {
                    if best_ov >= 3 {
                        return Some(bc.clone());
                    }
                    let rb = rb_norm.get_or_insert_with(|| {
                        let s: String = rbody.chars().take(3000).collect();
                        indike_builder::norm_sa_ascii(&s)
                    });
                    if contain(rb, rec_body_norm(bc)) >= 0.25 {
                        return Some(bc.clone());
                    }
                }
            }
        }
    }
    None
}

pub fn convert_coin_legend(text: &str, lang: &str, script: &str) -> (String, bool) {
    static RE_NON_INDIC: OnceLock<Regex> = OnceLock::new();
    static RE_SRI: OnceLock<Regex> = OnceLock::new();
    static RE_HUNT: OnceLock<Regex> = OnceLock::new();
    static RE_CHH: OnceLock<Regex> = OnceLock::new();
    static RE_CH: OnceLock<Regex> = OnceLock::new();
    static RE_SH: OnceLock<Regex> = OnceLock::new();

    let cleaned = clean_epig_markup(text);
    if cleaned.is_empty() {
        return (String::new(), false);
    }
    if RE_NON_INDIC
        .get_or_init(|| Regex::new(r"[\u{0370}-\u{03FF}\u{0600}-\u{06FF}\u{0590}-\u{05FF}\u{4E00}-\u{9FFF}]").unwrap())
        .is_match(&cleaned)
    {
        return (cleaned, false);
    }
    let span_conv = transliterate_native_spans(&cleaned);
    if span_conv != cleaned {
        return (fix_deva_hygiene(&span_conv), true);
    }
    if script == "Deva" || re_deva_any().is_match(&cleaned) {
        return (fix_deva_hygiene(&cleaned), false);
    }
    let ll = lang.to_lowercase();
    if COIN_INDIC_LANGS.contains(&ll.as_str()) {
        let mut s = RE_SRI
            .get_or_init(|| Regex::new(r"\bS['’]r[iīî]").unwrap())
            .replace_all(&cleaned, "Śrī")
            .into_owned();
        let is_drav = COIN_DRAVIDIAN_LANGS.contains(&ll.as_str());
        let has_hunt = RE_HUNT
            .get_or_init(|| Regex::new(r"[âêîôûÂÊÎÔÛ]|S['’]r").unwrap())
            .is_match(&cleaned);
        if has_hunt {
            s = RE_CHH
                .get_or_init(|| Regex::new(r"(?i)chh").unwrap())
                .replace_all(&s, "ch")
                .into_owned();
            s = RE_CH
                .get_or_init(|| Regex::new(r"(?i)ch").unwrap())
                .replace_all(&s, "c")
                .into_owned();
            s = RE_SH
                .get_or_init(|| Regex::new(r"(?i)sh").unwrap())
                .replace_all(&s, "ś")
                .into_owned();
        }
        s = if is_drav {
            s.replace('â', "ā")
                .replace('ê', "ē")
                .replace('î', "ī")
                .replace('ô', "ō")
                .replace('û', "ū")
                .replace('Â', "Ā")
                .replace('Ê', "Ē")
                .replace('Î', "Ī")
                .replace('Ô', "Ō")
                .replace('Û', "Ū")
        } else {
            s.replace('â', "ā")
                .replace('ê', "e")
                .replace('î', "ī")
                .replace('ô', "o")
                .replace('û', "ū")
                .replace('Â', "Ā")
                .replace('Ê', "E")
                .replace('Î', "Ī")
                .replace('Ô', "O")
                .replace('Û', "Ū")
        };
        return (latin_indic_to_deva(&s, is_drav), true);
    }
    (cleaned, false)
}

pub fn extract_inscription_body(md_text: &str) -> String {
    static RE_FM: OnceLock<Regex> = OnceLock::new();
    static RE_META: OnceLock<Regex> = OnceLock::new();
    static RE_DET: OnceLock<Regex> = OnceLock::new();

    let body = RE_FM
        .get_or_init(|| Regex::new(r"(?s)^\+\+\+\n.*?\n\+\+\+\s*").unwrap())
        .replace(md_text, "");
    let body = RE_META
        .get_or_init(|| Regex::new(r"(?m)^- \*\*(?:Pramāṇa|Published edition):\*\*[^\n]*\n*").unwrap())
        .replace_all(&body, "");
    RE_DET
        .get_or_init(|| Regex::new(r"(?s)</?details[^>]*>|<summary>.*?</summary>").unwrap())
        .replace_all(&body, "")
        .trim()
        .to_string()
}

fn collect_md_recursive(dir: &Path, out: &mut Vec<std::path::PathBuf>) -> Result<(), String> {
    if !dir.exists() {
        return Ok(());
    }
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let p = entry.path();
        if p.is_dir() {
            collect_md_recursive(&p, out)?;
        } else if p.extension().and_then(|e| e.to_str()) == Some("md") {
            out.push(p);
        }
    }
    Ok(())
}

pub fn collate_short_inscriptions(
    epig_root: &Path,
    max_body_bytes: usize,
    skip_top_dirs: &[String],
) -> Result<Map<String, Value>, String> {
    static RE_TITLE: OnceLock<Regex> = OnceLock::new();
    static RE_DATE: OnceLock<Regex> = OnceLock::new();
    static RE_YEAR: OnceLock<Regex> = OnceLock::new();
    static RE_FM: OnceLock<Regex> = OnceLock::new();

    let re_title = RE_TITLE.get_or_init(|| Regex::new(r#"(?m)^title\s*=\s*"([^"]+)""#).unwrap());
    let re_date = RE_DATE.get_or_init(|| Regex::new(r"· \*\*Date:\*\* ([^\n]+)").unwrap());
    let re_year = RE_YEAR.get_or_init(|| Regex::new(r"-?\d+").unwrap());
    let re_fm = RE_FM.get_or_init(|| Regex::new(r"(?s)^\+\+\+\n.*?\n\+\+\+\s*").unwrap());

    let skip_set: HashSet<&str> = skip_top_dirs.iter().map(String::as_str).collect();
    let mut collated_files = 0i64;
    let mut bundles_written = 0i64;
    let mut removed_files = 0i64;

    let mut top_dirs: Vec<std::path::PathBuf> = fs::read_dir(epig_root)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok().map(|x| x.path()))
        .collect();
    top_dirs.sort();

    for top_dir in top_dirs {
        let Some(name) = top_dir.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !top_dir.is_dir() || skip_set.contains(name) || name.starts_with('.') {
            continue;
        }
        let mut md_files = Vec::new();
        collect_md_recursive(&top_dir, &mut md_files)?;
        md_files.sort();

        let mut by_folder: BTreeMap<std::path::PathBuf, Vec<(i64, String, String, std::path::PathBuf)>> =
            BTreeMap::new();
        for md_f in md_files {
            let fname = md_f.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if fname == "_index.md" || fname == "00_short_inscriptions.md" {
                continue;
            }
            let bytes = fs::read(&md_f).map_err(|e| e.to_string())?;
            let txt = String::from_utf8_lossy(&bytes).into_owned();
            if txt.contains(r#"class="js_include""#) {
                continue;
            }
            let body_text = extract_inscription_body(&txt);
            if body_text.len() > max_body_bytes {
                continue;
            }
            let title = re_title
                .captures(&txt)
                .map(|c| c[1].to_string())
                .unwrap_or_else(|| md_f.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string());
            let date_s = re_date
                .captures(&txt)
                .map(|c| c[1].trim().to_string())
                .unwrap_or_default();
            let sort_yr = re_year
                .find(&date_s)
                .and_then(|m| m.as_str().parse::<i64>().ok())
                .unwrap_or(999_999);
            if let Some(parent) = md_f.parent() {
                by_folder
                    .entry(parent.to_path_buf())
                    .or_default()
                    .push((sort_yr, title, txt, md_f));
            }
        }

        for (folder, mut items) in by_folder {
            if items.len() < 2 && name != "indus" {
                continue;
            }
            items.sort_by(|a, b| {
                let fa = a.3.file_name().and_then(|n| n.to_str()).unwrap_or("");
                let fb = b.3.file_name().and_then(|n| n.to_str()).unwrap_or("");
                a.0.cmp(&b.0).then(a.1.cmp(&b.1)).then(fa.cmp(fb))
            });
            let idx_f = folder.join("_index.md");
            let mut folder_title = folder
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .replace(['_', '-'], " ");
            // titlecase fallback
            folder_title = folder_title
                .split_whitespace()
                .map(|w| {
                    let mut chs = w.chars();
                    match chs.next() {
                        Some(first) => first.to_uppercase().to_string() + chs.as_str(),
                        None => String::new(),
                    }
                })
                .collect::<Vec<_>>()
                .join(" ");
            if idx_f.exists() {
                if let Ok(idx_bytes) = fs::read(&idx_f) {
                    let idx_txt = String::from_utf8_lossy(&idx_bytes);
                    if let Some(cap) = re_title.captures(&idx_txt) {
                        folder_title = cap[1].trim_start_matches('+').to_string();
                    }
                }
            }
            let mut parts = vec![format!(
                "+++\ntitle = \"00 Short Inscriptions — {folder_title} (≤ {max_body_bytes} B)\"\nunicode_script = \"devanagari\"\n+++\n"
            )];
            let count = items.len() as i64;
            for (_, title, full_txt, md_f) in items {
                let content_body = re_fm.replace(&full_txt, "").trim().to_string();
                parts.push(format!("## {title}\n\n{content_body}"));
                fs::remove_file(&md_f).map_err(|e| e.to_string())?;
                removed_files += 1;
            }
            let bundle_path = folder.join("00_short_inscriptions.md");
            fs::write(bundle_path, format!("{}\n", parts.join("\n\n"))).map_err(|e| e.to_string())?;
            bundles_written += 1;
            collated_files += count;
        }
    }

    let mut stats = Map::new();
    stats.insert("collated_files".to_string(), Value::from(collated_files));
    stats.insert("bundles_written".to_string(), Value::from(bundles_written));
    stats.insert("removed_files".to_string(), Value::from(removed_files));
    Ok(stats)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_convert_inscription_text_indo_aryan_dravidian_kannada_tamil() {
        let (pra, did_pra) = convert_inscription_text("lājinā Piyadasinā duvāḍasa-vasābhisitenā", "pra", "Latn");
        assert!(did_pra);
        assert!(pra.contains("वसाभिसितेना"));
        assert!(!pra.contains('ॆ') && !pra.contains('ॊ'));

        let (ta, did_ta) = convert_inscription_text("svastiśrī koccaṭaiyapanmarāṉa Uṭaiyār śrīvallavadēvaṟku", "ta", "Latn");
        assert!(did_ta);
        assert!(ta.contains("कॊच्चटैयपन्मराऩ"), "{ta}");
        assert!(ta.contains("दे"), "{ta}");

        let (kn, did_kn) = convert_inscription_text("ಸ್ವಸ್ತಿ ಶ್ರೀ ವಿಜಯಾಭ್ಯುದಯ", "kn", "Knda");
        assert!(did_kn);
        assert!(kn.contains("स्वस्ति श्री विजयाभ्युदय"), "{kn}");

        let (ta_native, did_tn) = convert_inscription_text("முதல்", "ta", "Taml");
        assert!(did_tn);
        assert_eq!(ta_native, "मुदल्");
    }

    #[test]
    fn test_coin_legend_and_metadata() {
        let (grk, did) = convert_coin_legend("ΒΑΣΙΛΙΣΣΗΣ ΑΓΑΘΟΚΛΕΙΑΣ", "pgd", "Latn");
        assert!(!did && grk.contains("ΒΑΣΙΛΙΣΣΗΣ"));
        let (pgd, did2) = convert_coin_legend("maharajasa tratarasa dhramikasa stratasa", "pgd", "Latn");
        assert!(did2 && pgd.contains("महरजस त्रतरस"), "{pgd}");
        let meta = extract_metadata(
            "No. 5 — Ratnapur stone inscription of Jājalladeva, Chedi year 866",
            "Found at Ratnapur in Bilaspur district, Central Provinces, reign of Kalachuri Jajalladeva.",
            "India",
            "EI",
        );
        assert!(meta["regions"].contains(&"Madhya Pradesh & Chhattisgarh".to_string()));
        assert!(meta["people"].contains(&"Kalachuri".to_string()));
    }
}
