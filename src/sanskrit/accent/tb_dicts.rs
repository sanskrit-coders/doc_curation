//! Pure-Rust builder for `kyv-tb-pada-svara` and `kyv-tb-prakRti-svara` Babylon dictionaries
//! (and optionally `kyv-tk-*`) using `vidyut_kosha`, `vidyut_prakriya`, `sanscript`, and `md_curation`.

use fancy_regex::Regex as FRegex;
use md_curation::charmap::CharMap;
use md_curation::content_processor::details::common as details_common;
use md_curation::content_processor::include::seeker as include_seeker;
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use vidyut_kosha::entries::{PadaEntry, PratipadikaEntry};
use vidyut_prakriya::args::{Krdanta, Lakara, Linga, Vacana, Vibhakti};
use vidyut_prakriya::Vyakarana;
use walkdir::WalkDir;

use super::kosha::get_vidyut_kosha;
use super::shatapatha_solver::{
    deva_to_slp, fast_apply_us_marks, fast_scan_deva_syllables, is_dual_accent_word,
    normalize_lookup_key, slp_to_deva,
};

pub const TB_SOURCE_DIR: &str =
    "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/taittirIyam/sArasvata-vibhAgaH/brAhmaNam/sarva-prastutiH";
pub const TB_STATIC_URL_PREFIX: &str =
    "/vedAH_yajuH/taittirIyam/sArasvata-vibhAgaH/brAhmaNam/";
pub const TB_PADASVARA_DEST: &str =
    "/home/vvasuki/gitland/indic-dict/dicts/stardict-sanskrit-kAvya/kyv-tb-pada-svara";
pub const TB_PRAKRTI_DEST: &str =
    "/home/vvasuki/gitland/indic-dict/dicts/stardict-sanskrit-kAvya/kyv-tb-prakRti-svara";

pub const TK_SOURCE_DIR: &str =
    "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/taittirIyam/sArasvata-vibhAgaH/kAThakam/sarva-prastutiH";
pub const TK_STATIC_URL_PREFIX: &str =
    "/vedAH_yajuH/taittirIyam/sArasvata-vibhAgaH/kAThakam/";
pub const TK_PADASVARA_DEST: &str =
    "/home/vvasuki/gitland/indic-dict/dicts/stardict-sanskrit-kAvya/kyv-tk-pada-svara";
pub const TK_PRAKRTI_DEST: &str =
    "/home/vvasuki/gitland/indic-dict/dicts/stardict-sanskrit-kAvya/kyv-tk-prakRti-svara";

pub const MS_SOURCE_DIR: &str =
    "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/maitrAyaNIyam/saMhitA/sarva-prastutiH";
pub const MS_STATIC_URL_PREFIX: &str = "/vedAH_yajuH/maitrAyaNIyam/saMhitA/";
pub const MS_PADASVARA_DEST: &str =
    "/home/vvasuki/gitland/indic-dict/dicts/stardict-sanskrit-kAvya/kyv-ms-pada-svara";
pub const MS_PRAKRTI_DEST: &str =
    "/home/vvasuki/gitland/indic-dict/dicts/stardict-sanskrit-kAvya/kyv-ms-prakRti-svara";

pub const KS_SOURCE_DIR: &str =
    "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/kAThakam/kaTha-kapiShTalAH/saMhitA/sarva-prastutiH";
pub const KS_STATIC_URL_PREFIX: &str = "/vedAH_yajuH/kAThakam/kaTha-kapiShTalAH/saMhitA/";
pub const KS_PADASVARA_DEST: &str =
    "/home/vvasuki/gitland/indic-dict/dicts/stardict-sanskrit-kAvya/kyv-ks-pada-svara";
pub const KS_PRAKRTI_DEST: &str =
    "/home/vvasuki/gitland/indic-dict/dicts/stardict-sanskrit-kAvya/kyv-ks-prakRti-svara";

pub const SBM_SOURCE_DIR: &str =
    "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/vAjasaneyam/mAdhyandinam/shatapatha-brAhmaNam/sarva-prastutiH";
pub const SBM_STATIC_URL_PREFIX: &str =
    "/vedAH_yajuH/vAjasaneyam/mAdhyandinam/shatapatha-brAhmaNam/";
pub const SBM_PADASVARA_DEST: &str =
    "/home/vvasuki/gitland/indic-dict/dicts/stardict-sanskrit-kAvya/syv-sb-m-pada-svara";
pub const SBM_PRAKRTI_DEST: &str =
    "/home/vvasuki/gitland/indic-dict/dicts/stardict-sanskrit-kAvya/syv-sb-m-prakRti-svara";

pub const SBK_SOURCE_DIR: &str =
    "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/vAjasaneyam/kANvam/shatapatha-brAhmaNam/sarva-prastutiH";
pub const SBK_STATIC_URL_PREFIX: &str =
    "/vedAH_yajuH/vAjasaneyam/kANvam/shatapatha-brAhmaNam/";
pub const SBK_PADASVARA_DEST: &str =
    "/home/vvasuki/gitland/indic-dict/dicts/stardict-sanskrit-kAvya/syv-sb-k-pada-svara";
pub const SBK_PRAKRTI_DEST: &str =
    "/home/vvasuki/gitland/indic-dict/dicts/stardict-sanskrit-kAvya/syv-sb-k-prakRti-svara";

pub const VISHVASA_ROOT: &str = "/home/vvasuki/gitland/vishvAsa";
pub const VEDAWEB_RK_DIR: &str =
    "/home/vvasuki/gitland/vishvAsa/vedAH_Rk/static/shAkalam/saMhitA/sarvASh_TIkAH";

const US_UDATTA: char = '\u{1CD3}';
const US_SVARITA: char = '\u{1CD9}';
const DERIVATION_PREFIX: &str = "<i>व्युत्पत्तिः:</i> ";

fn re_pp_block() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"(?s)<details[^>]*>\s*<summary>\s*(पद-पाठः \(यान्त्रिकः[^<]*)</summary>(.*?)</details>")
            .unwrap()
    })
}

fn re_kandika_heading() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?m)^##\s+([०-९0-9]+)").unwrap())
}

fn parse_deva_or_ascii_int(s: &str) -> Option<i64> {
    let mut ascii = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_ascii_digit() {
            ascii.push(c);
        } else if ('०'..='९').contains(&c) {
            ascii.push((b'0' + (c as u32 - '०' as u32) as u8) as char);
        }
    }
    ascii.parse::<i64>().ok()
}

fn build_kandika_index(txt: &str) -> Vec<(usize, String)> {
    re_kandika_heading()
        .captures_iter(txt)
        .filter_map(|c| {
            let pos = c.get(0)?.start();
            let n = parse_deva_or_ascii_int(&c[1])?;
            Some((pos, n.to_string()))
        })
        .collect()
}

fn kandika_locus_at(base_locus: &str, k_idx: &[(usize, String)], byte_pos: usize) -> String {
    if k_idx.is_empty() {
        return base_locus.to_string();
    }
    let idx = k_idx.partition_point(|&(p, _)| p <= byte_pos);
    if idx > 0 {
        format!("{base_locus}.{}", k_idx[idx - 1].1)
    } else {
        base_locus.to_string()
    }
}

fn locus_for_sb_file(rel: &Path) -> Option<(Vec<i64>, String)> {
    let fname = rel.file_name()?.to_str()?;
    if fname.starts_with('_') || fname == "file_list.md" {
        return None;
    }
    let comps: Vec<&str> = rel.iter().filter_map(|c| c.to_str()).collect();
    let mut dir_nums: Vec<i64> = Vec::new();
    for part in &comps[..comps.len().saturating_sub(1)] {
        // Skip range folder headers like `01-05_bRhad-AraNyakopaniShat`, `01-02_madhu-kANDaH`
        let head = part.split('_').next().unwrap_or("");
        if head.contains('-') {
            continue;
        }
        if !head.is_empty() && head.chars().all(|c| c.is_ascii_digit()) {
            if let Ok(n) = head.parse::<i64>() {
                dir_nums.push(n);
            }
        }
    }
    let stem = rel.file_stem()?.to_str()?;
    let lead = stem.split(['_', '-']).next().unwrap_or("");
    let fnum = lead.parse::<i64>().ok()?;
    dir_nums.push(fnum);
    if dir_nums.len() < 2 {
        return None;
    }
    let loc = dir_nums
        .iter()
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join(".");
    Some((dir_nums, loc))
}

fn re_vyut_block() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(
            r"(?s)<details[^>]*>\s*<summary>\s*(स्वर-व्युत्पत्तिः[^<]*|पद-पाठः\s*\(यान्त्रिकः[^<]*)\s*</summary>(.*?)</details>",
        )
        .unwrap()
    })
}

fn re_js_include_url() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r#"<div\b[^>]*class="js_include"[^>]*url="([^"]+)""#).unwrap()
    })
}

fn re_all_accents() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[\u{0951}\u{0952}\u{1CD0}-\u{1CFF}]").unwrap())
}

fn re_deva_letter() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[\u{0905}-\u{0939}]").unwrap())
}

fn re_corpus_tag_strip() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r",?\s*\*(?:TS|RV|TB|TK|AV|SB-M|SB-K|ŚB|VS-M|VS-K|VS|KS|MS|MW|AV-P|TA|EK)\*(?:-[0-9]+(?:/[0-9]+)?|\s+[०-९0-9.\-]+\s+[^\s,;)]+)?").unwrap()
    })
}

fn re_sutra_marker() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?:पा[॰०]|फि[॰०]|उणा(?:दि)?[॰०]|वा[॰०])").unwrap())
}

fn re_comm_tail() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"[—–]\s*(?:भास्कर|सायण|हरदत्त|भट्टभास्कर|रङ्गरामानुज|शङ्कर)[^,;]*$").unwrap()
    })
}

fn re_entry_head() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^(.+?)\s*\((\d+)\)\s*$").unwrap())
}

fn re_looks_loci() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^(?:/\S+|\d+(?:[./:\-]\d+)+)").unwrap())
}

fn strip_all_accents(s: &str) -> String {
    re_all_accents().replace_all(s, "").into_owned()
}

fn is_devanagari(s: &str) -> bool {
    s.chars().any(|c| ('\u{0900}'..='\u{097F}').contains(&c))
}

fn assert_writable_dict_dest(dest: &Path) -> Result<(), String> {
    let s = dest.to_string_lossy().replace('\\', "/");
    if s.contains("raw_etexts/koshaH/indic-dict") {
        return Err(format!(
            "Refusing to write dictionary output to read-only mirror path: {s}"
        ));
    }
    Ok(())
}

/// Join compound members with common Devanagari internal sandhi to produce lookup headword aliases.
pub fn join_compound_sandhi(bare_hyph: &str) -> String {
    if !bare_hyph.contains('-') {
        return bare_hyph.to_string();
    }
    let parts: Vec<&str> = bare_hyph.split('-').filter(|p| !p.is_empty()).collect();
    if parts.len() < 2 {
        return bare_hyph.replace('-', "");
    }
    let mut joined = parts[0].to_string();
    for &nxt in &parts[1..] {
        joined = join_two_compound_parts(&joined, nxt);
    }
    joined
}

fn join_two_compound_parts(left: &str, right: &str) -> String {
    static RULES: OnceLock<Vec<(FRegex, &'static str)>> = OnceLock::new();
    let rules = RULES.get_or_init(|| {
        let raw: &[(&str, &str)] = &[
            (r"त्-(?=[चछ])", "च्"),
            (r"त्-(?=[जझ])", "ज्"),
            (r"त्-(?=[टठ])", "ट्"),
            (r"त्-(?=[डढ])", "ड्"),
            (r"त्-(?=ल)", "ल्"),
            (r"त्-(?=[गघदधबभयरवहअआइईउऊऋएऐओऔ])", "द्"),
            (r"त्-(?=[नम])", "न्"),
            (r"म्-(?=[यरलवशषसह])", "ं"),
            (r"([िीुूृेोौ])ः-(?=[कखपफ])", "${1}ष्"),
            (r"ः-(?=[कखपफ])", "स्"),
            (r"ः-अ", "र"),
            (r"ः-आ", "रा"),
            (r"ः-इ", "रि"),
            (r"ः-ई", "री"),
            (r"ः-उ", "रु"),
            (r"ः-ऊ", "रू"),
            (r"ः-ऋ", "रृ"),
            (r"ः-ए", "रे"),
            (r"ः-ओ", "रो"),
            (r"(?<=[ाआ])ः-(?=र)", ""),
            (r"(?<=[ािीुूृॄेैोौआइईउऊऋएऐओऔ])ः-(?=[गघदधबभयवरलहजझमन])", "र्"),
            (r"(?<![ािीुूृॄेैोौआइईउऊऋएऐओऔ\u{094D}])ः-(?=[गघदधबभयवरलहजझमन])", "ो"),
        ];
        raw.iter()
            .map(|(p, r)| (FRegex::new(p).unwrap(), *r))
            .collect()
    });
    if let Some(v) = vowel_sandhi_seam(left, right) {
        return v;
    }
    let joined = format!("{left}-{right}");
    for (re, rep) in rules {
        if let Ok(cow) = std::panic::catch_unwind(|| re.replace(&joined, *rep).into_owned()) {
            if cow != joined {
                return cow;
            }
        }
    }
    format!("{left}{right}")
}

fn vowel_sandhi_seam(left: &str, right: &str) -> Option<String> {
    let r_first = right.chars().next()?;
    let r_rest = &right[r_first.len_utf8()..];
    let l_last = left.chars().last()?;
    let l_base = &left[..left.len() - l_last.len_utf8()];

    let is_cons = |c: char| ('\u{0915}'..='\u{0939}').contains(&c);
    // Implicit 'a' on final consonant or explicit 'ा'
    if is_cons(l_last) || l_last == 'ा' {
        let stem = if l_last == 'ा' { l_base } else { left };
        return match r_first {
            'अ' | 'आ' => Some(format!("{stem}ा{r_rest}")),
            'इ' | 'ई' => Some(format!("{stem}े{r_rest}")),
            'उ' | 'ऊ' => Some(format!("{stem}ो{r_rest}")),
            'ऋ' => Some(format!("{stem}र्{r_rest}")),
            'ए' | 'ऐ' => Some(format!("{stem}ै{r_rest}")),
            'ओ' | 'औ' => Some(format!("{stem}ौ{r_rest}")),
            _ => None,
        };
    }
    if l_last == 'ि' || l_last == 'ी' {
        return match r_first {
            'इ' | 'ई' => Some(format!("{l_base}ी{r_rest}")),
            'अ' => Some(format!("{l_base}्य{r_rest}")),
            'आ' => Some(format!("{l_base}्या{r_rest}")),
            'उ' => Some(format!("{l_base}्यु{r_rest}")),
            'ऊ' => Some(format!("{l_base}्यू{r_rest}")),
            'ए' => Some(format!("{l_base}्ये{r_rest}")),
            'ओ' => Some(format!("{l_base}्यो{r_rest}")),
            _ => None,
        };
    }
    if l_last == 'ु' || l_last == 'ू' {
        return match r_first {
            'उ' | 'ऊ' => Some(format!("{l_base}ू{r_rest}")),
            'अ' => Some(format!("{l_base}्व{r_rest}")),
            'आ' => Some(format!("{l_base}्वा{r_rest}")),
            'इ' => Some(format!("{l_base}्वि{r_rest}")),
            'ई' => Some(format!("{l_base}्वी{r_rest}")),
            'ए' => Some(format!("{l_base}्वे{r_rest}")),
            _ => None,
        };
    }
    None
}

fn locus_for_tb_file(rel: &Path) -> Option<(Vec<i64>, String)> {
    let fname = rel.file_name()?.to_str()?;
    if fname.starts_with('_') || fname == "file_list.md" {
        return None;
    }
    let mut nums: Vec<i64> = Vec::new();
    let comps: Vec<&str> = rel.iter().filter_map(|c| c.to_str()).collect();
    for part in &comps[..comps.len().saturating_sub(1)] {
        let head = part.split('_').next().unwrap_or("");
        if !head.is_empty() && head.chars().all(|c| c.is_ascii_digit()) {
            if let Ok(n) = head.parse::<i64>() {
                nums.push(n);
            }
        }
    }
    let stem = rel.file_stem()?.to_str()?;
    let stem_head = stem.split('_').next().unwrap_or("");
    if !stem_head.is_empty() && stem_head.chars().all(|c| c.is_ascii_digit()) {
        if let Ok(n) = stem_head.parse::<i64>() {
            nums.push(n);
        }
    } else if !nums.is_empty() {
        let mut sort_key = nums.clone();
        sort_key.push(999);
        let loc = format!(
            "{}.{}",
            nums.iter().map(|n| n.to_string()).collect::<Vec<_>>().join("."),
            stem
        );
        return Some((sort_key, loc));
    }
    if nums.is_empty() {
        return None;
    }
    let loc = nums
        .iter()
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join(".");
    Some((nums, loc))
}

fn clean_pada_token(raw_pada: &str) -> Option<String> {
    if raw_pada.is_empty()
        || raw_pada.contains('→')
        || raw_pada.contains("[[")
        || raw_pada.chars().any(|c| "*[]?!=".contains(c))
    {
        return None;
    }
    let mut pada = raw_pada
        .replace('\u{200D}', "")
        .replace('\u{200C}', "")
        .replace("ᳫँ", "ँ")
        .replace("ᳫं", "ं");
    pada = pada
        .trim_matches(|c: char| "।॥, ;:".contains(c))
        .to_string();
    while pada.contains("--") {
        pada = pada.replace("--", "-");
    }
    pada = pada.trim_matches('-').to_string();
    let first = pada.chars().next()?;
    if !re_deva_letter().is_match(&pada)
        || !(('\u{0905}'..='\u{0939}').contains(&first) || first == '\u{0960}' || first == '\u{0961}')
    {
        return None;
    }
    if pada.contains('\u{0951}') || pada.contains('\u{0952}') || pada.contains('\u{1CD6}') {
        return None;
    }
    let n_acc = pada.chars().filter(|&c| c == US_UDATTA || c == US_SVARITA).count();
    if n_acc > 1 && !is_dual_accent_word(&normalize_lookup_key(&pada)) {
        return None;
    }
    Some(pada)
}

fn extract_padas_from_block(body: &str) -> (Vec<String>, usize) {
    let lines: Vec<&str> = body
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect();
    let mut padas = Vec::new();
    let mut skipped = 0usize;
    if lines.iter().any(|l| l.starts_with("- ")) {
        for ln in lines {
            let Some(rest) = ln.strip_prefix("- ") else {
                continue;
            };
            let raw = rest.trim();
            if raw.contains('→') || raw.contains("[[") {
                skipped += 1;
                continue;
            }
            let head = raw.split('(').next().unwrap_or("").trim();
            if let Some(tok) = clean_pada_token(head) {
                padas.push(tok);
            } else {
                skipped += 1;
            }
        }
    } else {
        for piece in body.split(|c: char| c == '।' || c == '॥' || c.is_whitespace()) {
            if piece.is_empty() {
                continue;
            }
            if let Some(tok) = clean_pada_token(piece) {
                padas.push(tok);
            } else {
                skipped += 1;
            }
        }
    }
    (padas, skipped)
}

fn clean_svara_derivation_note(raw_note: &str) -> String {
    let s = raw_note.trim();
    if s.is_empty()
        || ["→", "[[", "??", "!!", "+++", "<", ">"]
            .iter()
            .any(|b| s.contains(b))
    {
        return String::new();
    }
    let stripped = re_corpus_tag_strip().replace_all(s, "").into_owned();
    let mut parts_out: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for seg in stripped.split(';') {
        let seg = re_comm_tail().replace(seg, "").into_owned();
        let seg: String = seg.split_whitespace().collect::<Vec<_>>().join(" ");
        let seg = seg.trim_matches(|c: char| " ,;।".contains(c)).to_string();
        if seg.is_empty() || !re_sutra_marker().is_match(&seg) {
            continue;
        }
        if [
            "मूले ",
            "अनेकोदात्त",
            "स्वरव्यत्यय",
            "Non-differing",
            "मूल-पाठः",
        ]
        .iter()
        .any(|sk| seg.contains(sk))
        {
            continue;
        }
        let seg = seg
            .replace("पा०", "पा॰")
            .replace("फि०", "फि॰")
            .replace("उणा०", "उणा॰")
            .replace("वा०", "वा॰");
        if seen.insert(seg.clone()) {
            parts_out.push(seg);
        }
    }
    let cleaned = parts_out.join("; ");
    if cleaned.is_empty() || cleaned.chars().count() > 150 {
        String::new()
    } else {
        cleaned
    }
}

fn extract_svara_derivations_from_text(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for cap in re_vyut_block().captures_iter(text) {
        let body = cap.get(2).map(|m| m.as_str()).unwrap_or("");
        for line in body.lines() {
            let ln = line.trim();
            let Some(rest) = ln.strip_prefix("- ") else {
                continue;
            };
            if rest.contains('→') || rest.contains("[[") || !rest.ends_with(')') {
                continue;
            }
            let Some(lp) = rest.find('(') else {
                continue;
            };
            let pada_raw = rest[..lp].trim();
            let note = rest[lp + 1..rest.len() - 1].trim();
            if pada_raw.is_empty()
                || note.is_empty()
                || pada_raw.chars().any(|c| "*[]?!=".contains(c))
                || pada_raw.contains('\u{0951}')
                || pada_raw.contains('\u{0952}')
                || pada_raw.contains('\u{1CD6}')
            {
                continue;
            }
            let pada = pada_raw
                .replace('\u{200D}', "")
                .replace('\u{200C}', "")
                .replace("ᳫँ", "ँ")
                .replace("ᳫं", "ं")
                .trim_matches(|c: char| "।॥, ;:".contains(c))
                .to_string();
            if pada.is_empty() || !is_devanagari(&pada) {
                continue;
            }
            let cleaned = clean_svara_derivation_note(note);
            if !cleaned.is_empty() {
                out.push((pada, cleaned));
            }
        }
    }
    out
}

fn looks_like_loci_part(part: &str) -> bool {
    let s = part.trim();
    if s.is_empty() {
        return false;
    }
    if re_looks_loci().is_match(s) {
        return true;
    }
    // Every comma-separated token must be a numeric/slash citation or `… (+N)`
    let mut any = false;
    for tok in s.split(',') {
        let t = tok.trim();
        if t.is_empty() {
            continue;
        }
        any = true;
        if t.starts_with("… (+") && t.ends_with(')') {
            continue;
        }
        if !re_looks_loci().is_match(t) {
            return false;
        }
    }
    any
}

/// Parse existing `.babylon` to preserve corpus-grounded brief meanings & derivations.
fn load_existing_babylon_metadata(
    path: &Path,
) -> (HashMap<String, String>, HashMap<String, Vec<String>>) {
    let mut briefs: HashMap<String, String> = HashMap::new();
    let mut derivs: HashMap<String, Vec<String>> = HashMap::new();
    let Ok(txt) = fs::read_to_string(path) else {
        return (briefs, derivs);
    };
    for blk in txt.split("\n\n") {
        let lines: Vec<&str> = blk.lines().collect();
        if lines.len() < 2 || lines[0].starts_with('#') {
            continue;
        }
        let body = lines[1..].join("<br>");
        let raw_parts: Vec<&str> = body.split("<br>").map(|p| p.trim()).collect();
        if raw_parts.is_empty() {
            continue;
        }
        let Some(cap) = re_entry_head().captures(raw_parts[0]) else {
            continue;
        };
        let key_head = cap[1].trim().to_string();
        let mut non_deriv: Vec<&str> = Vec::new();
        for &p in &raw_parts[1..] {
            if let Some(payload) = p.strip_prefix(DERIVATION_PREFIX) {
                let entry = derivs.entry(key_head.clone()).or_default();
                for seg in payload.split(" · ") {
                    let sg = seg.trim();
                    if !sg.is_empty() && !entry.iter().any(|x| x == sg) {
                        entry.push(sg.to_string());
                    }
                }
            } else if !p.is_empty() {
                non_deriv.push(p);
            }
        }
        // For padasvara / nominal prakrti: [brief, loci] or [brief] (if not loci)
        // For dhatu (`[धातुः]`): [brief, forms_str, loci] or [forms_str, loci]
        if key_head.contains("[धातुः]") {
            if let Some(&first) = non_deriv.first() {
                // forms_str contains ` (` with digits and `·` or ends with `(\d+)`
                let is_forms = re_entry_head().is_match(first.split(" · ").next().unwrap_or(""));
                if !is_forms && !looks_like_loci_part(first) {
                    let dh = key_head
                        .split(" [धातुः]")
                        .next()
                        .unwrap_or(&key_head)
                        .trim()
                        .to_string();
                    briefs.entry(dh).or_insert_with(|| first.to_string());
                }
            }
        } else if let Some(&first) = non_deriv.first() {
            if !looks_like_loci_part(first) {
                briefs.entry(key_head.clone()).or_insert_with(|| first.to_string());
                let bare = strip_all_accents(&key_head)
                    .split(" [")
                    .next()
                    .unwrap_or("")
                    .trim()
                    .replace('ँ', "ं");
                if !bare.is_empty() {
                    briefs.entry(bare).or_insert_with(|| first.to_string());
                }
            }
        }
    }
    (briefs, derivs)
}

fn build_visvara_headwords(visvara: &str) -> Vec<String> {
    let mut base: Vec<String> = vec![visvara.to_string()];
    let char_cnt = visvara.chars().count();
    if visvara.ends_with('ः') && char_cnt > 2 {
        base.push(visvara[..visvara.len() - 'ः'.len_utf8()].to_string());
    } else if visvara.ends_with("म्") && char_cnt > 3 {
        base.push(visvara[..visvara.len() - "म्".len()].to_string());
    }
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for hw in base {
        if !hw.is_empty() && seen.insert(hw.clone()) {
            out.push(hw.clone());
        }
        if hw.contains('ँ') {
            let alt = hw.replace('ँ', "ं");
            if !alt.is_empty() && seen.insert(alt.clone()) {
                out.push(alt);
            }
        }
    }
    out
}

fn merge_headwords(visvara: &str, extras: Option<&BTreeSet<String>>) -> Vec<String> {
    let mut out = build_visvara_headwords(visvara);
    let mut seen: HashSet<String> = out.iter().cloned().collect();
    if let Some(ex) = extras {
        for e in ex {
            if !e.is_empty() && e != visvara {
                for hw in build_visvara_headwords(e) {
                    if seen.insert(hw.clone()) {
                        out.push(hw);
                    }
                }
            }
        }
    }
    out
}

fn write_babylon_file(
    dest_dir: &Path,
    dict_name: &str,
    entries: &[(Vec<String>, String)],
) -> Result<PathBuf, String> {
    assert_writable_dict_dest(dest_dir)?;
    fs::create_dir_all(dest_dir).map_err(|e| e.to_string())?;
    let bab_path = dest_dir.join(format!("{dict_name}.babylon"));
    let mut out = String::with_capacity(entries.len() * 80);
    out.push('\n');
    out.push_str(&format!("#bookname={dict_name} (sa-sa)\n"));
    out.push_str("#sametypesequence=h\n");
    out.push_str("#stripmethod=keep\n\n");
    for (hws, meaning) in entries {
        out.push_str(&hws.join("|"));
        out.push('\n');
        out.push_str(meaning);
        out.push_str("\n\n");
    }
    fs::write(&bab_path, out).map_err(|e| e.to_string())?;
    Ok(bab_path)
}

#[derive(Debug, Clone)]
pub struct TbDictBuildStats {
    pub padasvara_entries: usize,
    pub padasvara_tokens: usize,
    pub padasvara_skipped: usize,
    pub prakrti_entries: usize,
    pub prakrti_nominals: usize,
    pub prakrti_dhatus: usize,
}

fn locus_for_tk_file(rel: &Path) -> Option<(Vec<i64>, String)> {
    let fname = rel.file_name()?.to_str()?;
    if fname.starts_with('_') || fname == "file_list.md" {
        return None;
    }
    let mut nums: Vec<i64> = Vec::new();
    let comps: Vec<&str> = rel.iter().filter_map(|c| c.to_str()).collect();
    for part in &comps[..comps.len().saturating_sub(1)] {
        let head = part.split('_').next().unwrap_or("");
        if !head.is_empty() && head.chars().all(|c| c.is_ascii_digit()) {
            if let Ok(n) = head.parse::<i64>() {
                nums.push(n);
            }
        }
    }
    let stem = rel.file_stem()?.to_str()?;
    let stem_parts: Vec<&str> = stem.split('_').collect();
    if let Some(&s0) = stem_parts.first() {
        if !s0.is_empty() && s0.chars().all(|c| c.is_ascii_digit()) {
            if let Ok(n) = s0.parse::<i64>() {
                nums.push(n);
            }
            if let Some(&s1) = stem_parts.get(1) {
                if !s1.is_empty() && s1.chars().all(|c| c.is_ascii_digit()) {
                    if let Ok(n) = s1.parse::<i64>() {
                        nums.push(n);
                    }
                }
            }
        }
    }
    if nums.is_empty() {
        return None;
    }
    let loc = nums
        .iter()
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join(".");
    Some((nums, loc))
}

fn locus_for_ms_file(rel: &Path) -> Option<(Vec<i64>, String)> {
    let fname = rel.file_name()?.to_str()?;
    if fname.starts_with('_') || fname == "file_list.md" {
        return None;
    }
    let mut nums: Vec<i64> = Vec::new();
    let comps: Vec<&str> = rel.iter().filter_map(|c| c.to_str()).collect();
    for part in &comps[..comps.len().saturating_sub(1)] {
        let head = part.split('_').next().unwrap_or("");
        if !head.is_empty() && head.chars().all(|c| c.is_ascii_digit()) {
            if let Ok(n) = head.parse::<i64>() {
                nums.push(n);
            }
        }
    }
    let stem = rel.file_stem()?.to_str()?;
    let lead = stem.split(['_', '-']).next().unwrap_or("");
    if !lead.is_empty() && lead.chars().all(|c| c.is_ascii_digit()) {
        if let Ok(n) = lead.parse::<i64>() {
            nums.push(n);
        }
    }
    if nums.is_empty() {
        return None;
    }
    let loc = nums
        .iter()
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join(".");
    Some((nums, loc))
}

fn locus_for_ks_file(rel: &Path) -> Option<(Vec<i64>, String)> {
    let fname = rel.file_name()?.to_str()?;
    if fname.starts_with('_') || fname == "file_list.md" {
        return None;
    }
    let comps: Vec<&str> = rel.iter().filter_map(|c| c.to_str()).collect();
    let mut dir_nums: Vec<i64> = Vec::new();
    for part in &comps[..comps.len().saturating_sub(1)] {
        let head = part.split('_').next().unwrap_or("");
        if !head.is_empty() && head.chars().all(|c| c.is_ascii_digit()) {
            if let Ok(n) = head.parse::<i64>() {
                dir_nums.push(n);
            }
        }
    }
    let stem = rel.file_stem()?.to_str()?;
    let lead = stem.split(['_', '-']).next().unwrap_or("");
    let file_num = lead.parse::<i64>().ok()?;
    if dir_nums.len() >= 2 && dir_nums[0] == 5 {
        let sk = vec![dir_nums[0], dir_nums[1], file_num];
        let loc = format!("{}.{}.{}", dir_nums[0], dir_nums[1], file_num);
        return Some((sk, loc));
    }
    if let Some(&sth) = dir_nums.last() {
        let mut sk = dir_nums.clone();
        sk.push(file_num);
        let loc = format!("{sth}.{file_num}");
        return Some((sk, loc));
    }
    None
}

/// Build `kyv-tb-pada-svara` in pure Rust (including TB-owned `js_include` static files).
pub fn build_tb_padasvara(
    source_dir: &Path,
    dest_dir: &Path,
    vishvasa_root: &Path,
) -> Result<(usize, usize, usize), String> {
    build_taittiriya_padasvara("tb", source_dir, dest_dir, vishvasa_root)
}

/// Build `kyv-{tb,tk,ms,ks}-pada-svara` in pure Rust.
pub fn build_taittiriya_padasvara(
    corpus: &str,
    source_dir: &Path,
    dest_dir: &Path,
    vishvasa_root: &Path,
) -> Result<(usize, usize, usize), String> {
    assert_writable_dict_dest(dest_dir)?;
    let cp = corpus.to_ascii_lowercase();
    let is_sb = cp == "sb-m" || cp == "sb-k";
    let (dict_name, static_url_prefix, title_desc) = match cp.as_str() {
        "tk" => (
            "kyv-tk-pada-svara",
            TK_STATIC_URL_PREFIX,
            "Kṛṣṇa Yajurveda Taittirīya Kāṭhaka padapāṭha",
        ),
        "ms" => (
            "kyv-ms-pada-svara",
            MS_STATIC_URL_PREFIX,
            "Kṛṣṇa Yajurveda Maitrāyaṇī Saṃhitā padapāṭha",
        ),
        "ks" => (
            "kyv-ks-pada-svara",
            KS_STATIC_URL_PREFIX,
            "Kṛṣṇa Yajurveda Kāṭhaka Saṃhitā padapāṭha",
        ),
        "sb-m" => (
            "syv-sb-m-pada-svara",
            SBM_STATIC_URL_PREFIX,
            "Śukla Yajurveda Mādhyandina Śatapatha Brāhmaṇa padapāṭha",
        ),
        "sb-k" => (
            "syv-sb-k-pada-svara",
            SBK_STATIC_URL_PREFIX,
            "Śukla Yajurveda Kāṇva Śatapatha Brāhmaṇa padapāṭha",
        ),
        _ => (
            "kyv-tb-pada-svara",
            TB_STATIC_URL_PREFIX,
            "Kṛṣṇa Yajurveda Taittirīya Brāhmaṇa padapāṭha",
        ),
    };
    let existing_bab = dest_dir.join(format!("{dict_name}.babylon"));
    let (existing_briefs, existing_derivs) = load_existing_babylon_metadata(&existing_bab);

    let mut md_items: Vec<(Vec<i64>, String, PathBuf)> = Vec::new();
    for entry in WalkDir::new(source_dir).into_iter().filter_map(|e| e.ok()) {
        if !entry.file_type().is_file() {
            continue;
        }
        let p = entry.path();
        if p.extension().and_then(|s| s.to_str()) != Some("md") {
            continue;
        }
        if let Ok(rel) = p.strip_prefix(source_dir) {
            let loc_opt = match cp.as_str() {
                "tk" => locus_for_tk_file(rel),
                "ms" => locus_for_ms_file(rel),
                "ks" => locus_for_ks_file(rel),
                "sb-m" | "sb-k" => locus_for_sb_file(rel),
                _ => locus_for_tb_file(rel),
            };
            if let Some((sk, loc)) = loc_opt {
                md_items.push((sk, loc, p.to_path_buf()));
            }
        }
    }
    md_items.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut loci: HashMap<String, Vec<String>> = HashMap::new();
    let mut deriv_counts: HashMap<String, HashMap<String, usize>> = HashMap::new();
    let mut skipped = 0usize;

    let mut static_pp_cache: HashMap<String, (Vec<String>, usize)> = HashMap::new();
    let mut static_deriv_cache: HashMap<String, Vec<(String, String)>> = HashMap::new();

    let ingest_derivs = |pairs: &[(String, String)],
                         dc: &mut HashMap<String, HashMap<String, usize>>| {
        for (pada, d) in pairs {
            *dc.entry(pada.clone())
                .or_default()
                .entry(d.clone())
                .or_insert(0) += 1;
            if pada.contains('ँ') {
                *dc.entry(pada.replace('ँ', "ं"))
                    .or_default()
                    .entry(d.clone())
                    .or_insert(0) += 1;
            }
        }
    };

    for (_, locus, path) in &md_items {
        let Ok(txt) = fs::read_to_string(path) else {
            continue;
        };
        let cmap = CharMap::new(&txt);
        let inc_spans: Vec<(usize, usize)> = details_common::get_js_include_spans(&txt)
            .into_iter()
            .map(|(a, b)| (cmap.byte_index(a), cmap.byte_index(b)))
            .collect();

        let k_idx = if is_sb {
            build_kandika_index(&txt)
        } else {
            Vec::new()
        };

        // 1. Native `पद-पाठः (यान्त्रिकः)` blocks outside js_include
        for cap in re_pp_block().captures_iter(&txt) {
            let m0 = cap.get(0).unwrap();
            if inc_spans.iter().any(|&(a, b)| m0.start() >= a && m0.start() < b) {
                continue;
            }
            let title = cap.get(1).map(|m| m.as_str()).unwrap_or("");
            if cp == "sb-m" && title.contains("काण्व-ब्राह्मणम्") {
                continue;
            }
            if cp == "sb-k" && title.contains("माध्यन्दिन-ब्राह्मणम्") {
                continue;
            }
            let body = cap.get(2).map(|m| m.as_str()).unwrap_or("");
            let eff_locus = if is_sb {
                kandika_locus_at(locus, &k_idx, m0.start())
            } else {
                locus.clone()
            };
            let (padas, sk) = extract_padas_from_block(body);
            skipped += sk;
            for pada in padas {
                *counts.entry(pada.clone()).or_insert(0) += 1;
                let lv = loci.entry(pada).or_default();
                if lv.last().map(|s| s.as_str()) != Some(eff_locus.as_str()) {
                    lv.push(eff_locus.clone());
                }
            }
        }

        // 2. Derivations from native blocks
        if txt.contains("स्वर-व्युत्पत्तिः") || txt.contains("यान्त्रिकः") {
            let pairs = extract_svara_derivations_from_text(&txt);
            ingest_derivs(&pairs, &mut deriv_counts);
        }

        // 3. Follow js_include links:
        //    - For corpus-owned static files (and for SB-K, shared SB-M brāhmaṇa static files),
        //      ALSO collect their native `पद-पाठः (यान्त्रिकः)` padas under this locus!
        //    - For all `/vedAH...` static files, collect svara derivations.
        if txt.contains("js_include") {
            let vroot_str = vishvasa_root.to_string_lossy();
            let cur_str = path.to_string_lossy();
            for cap in re_js_include_url().captures_iter(&txt) {
                let inc_start = cap.get(0).unwrap().start();
                let url = &cap[1];
                if !url.starts_with("/vedAH") {
                    continue;
                }
                let Some(resolved) =
                    include_seeker::resolve_include_file_path(url, &vroot_str, Some(&cur_str))
                else {
                    continue;
                };
                if !Path::new(&resolved).is_file() {
                    continue;
                }
                // Derivations
                let dpairs = static_deriv_cache
                    .entry(resolved.clone())
                    .or_insert_with(|| {
                        fs::read_to_string(&resolved)
                            .map(|s| extract_svara_derivations_from_text(&s))
                            .unwrap_or_default()
                    });
                ingest_derivs(dpairs, &mut deriv_counts);

                // Corpus-owned static padapāṭhas
                let matches_static_owner = url.starts_with(static_url_prefix)
                    || (cp == "sb-k" && url.starts_with(SBM_STATIC_URL_PREFIX));
                if matches_static_owner && !url.contains("/vishvAsa-prastutiH/") {
                    let (spadas, ssk) = static_pp_cache
                        .entry(resolved.clone())
                        .or_insert_with(|| {
                            let Ok(stxt) = fs::read_to_string(&resolved) else {
                                return (Vec::new(), 0);
                            };
                            let scmap = CharMap::new(&stxt);
                            let sspans: Vec<(usize, usize)> =
                                details_common::get_js_include_spans(&stxt)
                                    .into_iter()
                                    .map(|(a, b)| (scmap.byte_index(a), scmap.byte_index(b)))
                                    .collect();
                            let blocks: Vec<(&str, &str)> = re_pp_block()
                                .captures_iter(&stxt)
                                .filter_map(|c2| {
                                    let m0 = c2.get(0)?;
                                    if sspans.iter().any(|&(a, b)| m0.start() >= a && m0.start() < b) {
                                        return None;
                                    }
                                    Some((
                                        c2.get(1).map(|m| m.as_str()).unwrap_or(""),
                                        c2.get(2).map(|m| m.as_str()).unwrap_or(""),
                                    ))
                                })
                                .collect();
                            let has_kanva = blocks.iter().any(|(t, _)| t.contains("काण्व-ब्राह्मणम्"));
                            let mut all_p = Vec::new();
                            let mut all_sk = 0usize;
                            for (t, b) in blocks {
                                if cp == "sb-m" && t.contains("काण्व-ब्राह्मणम्") {
                                    continue;
                                }
                                if cp == "sb-k" && has_kanva && !t.contains("काण्व-ब्राह्मणम्") {
                                    continue;
                                }
                                let (ps, sk) = extract_padas_from_block(b);
                                all_p.extend(ps);
                                all_sk += sk;
                            }
                            (all_p, all_sk)
                        });
                    skipped += *ssk;
                    let eff_locus = if is_sb {
                        kandika_locus_at(locus, &k_idx, inc_start)
                    } else {
                        locus.clone()
                    };
                    for pada in spadas.iter() {
                        *counts.entry(pada.clone()).or_insert(0) += 1;
                        let lv = loci.entry(pada.clone()).or_default();
                        if lv.last().map(|s| s.as_str()) != Some(eff_locus.as_str()) {
                            lv.push(eff_locus.clone());
                        }
                    }
                }
            }
        }
    }

    // Build extra compound headwords
    let mut extra_hws: HashMap<String, BTreeSet<String>> = HashMap::new();
    let mut visvara_to_sasvara: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for sasvara in counts.keys() {
        let visvara_raw = strip_all_accents(sasvara)
            .replace(['ऽ', '-'], "")
            .replace(['१', '२', '३', '1', '2', '3'], "");
        let visvara = visvara_raw.trim().to_string();
        if visvara.is_empty() {
            continue;
        }
        visvara_to_sasvara
            .entry(visvara.clone())
            .or_default()
            .push(sasvara.clone());
        if sasvara.contains('-') {
            let bare_hyph = strip_all_accents(sasvara);
            let joined = join_compound_sandhi(&bare_hyph);
            if !joined.is_empty() && joined != visvara {
                extra_hws.entry(visvara.clone()).or_default().insert(joined);
            }
        }
    }

    // Merge fresh + preserved derivations
    let mut merged_derivs: HashMap<String, Vec<String>> = HashMap::new();
    for (pada, ctr) in deriv_counts {
        let mut items: Vec<(String, usize)> = ctr.into_iter().collect();
        items.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        merged_derivs.insert(pada, items.into_iter().map(|(d, _)| d).collect());
    }
    for (pada, old_d) in existing_derivs {
        let entry = merged_derivs.entry(pada).or_default();
        for d in old_d {
            if !entry.contains(&d) {
                entry.push(d);
            }
        }
    }

    let mut defs: Vec<(Vec<String>, String)> = Vec::new();
    for (visvara, mut variants) in visvara_to_sasvara {
        variants.sort_by(|a, b| counts[b].cmp(&counts[a]).then_with(|| a.cmp(b)));
        let hws = merge_headwords(&visvara, extra_hws.get(&visvara));
        for sasvara in variants {
            let freq = counts[&sasvara];
            let shown = loci
                .get(&sasvara)
                .map(|v| v.join(", "))
                .unwrap_or_default();
            let brief = existing_briefs
                .get(&sasvara)
                .or_else(|| existing_briefs.get(&sasvara.replace('ँ', "ं")))
                .cloned()
                .unwrap_or_default();
            let deriv_line = merged_derivs
                .get(&sasvara)
                .or_else(|| merged_derivs.get(&sasvara.replace('ँ', "ं")))
                .filter(|v| !v.is_empty())
                .map(|v| format!("{DERIVATION_PREFIX}{}", v.join(" · ")))
                .unwrap_or_default();
            let mut body_parts = vec![format!("{sasvara} ({freq})")];
            if !brief.is_empty() {
                body_parts.push(brief);
            }
            if !deriv_line.is_empty() {
                body_parts.push(deriv_line);
            }
            if !shown.is_empty() {
                body_parts.push(shown);
            }
            defs.push((hws.clone(), body_parts.join("<br>")));
        }
    }

    write_babylon_file(dest_dir, dict_name, &defs)?;
    let readme = format!(
        "## {dict_name}\n\
- {title_desc} (US accent notation).\n\
- Built by pure-Rust `doc-curation accent rebuild-tb-dicts` from `पद-पाठः (यान्त्रिकः)` blocks.\n"
    );
    let _ = fs::write(dest_dir.join("README.md"), readme);

    let total_tokens: usize = counts.values().sum();
    Ok((defs.len(), total_tokens, skipped))
}

// ---------------------------------------------------------------------------
// Pure-Rust `kyv-tb-prakRti-svara` builder
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct VedawebEntry {
    pos: String,
    stems: Vec<String>,
}

fn clean_vedaweb_iast_to_deva(iast: &str) -> String {
    let mut s = String::new();
    for c in unicode_normalization::UnicodeNormalization::nfd(iast) {
        if matches!(c, '\u{0301}' | '\u{0300}' | '\u{0302}' | '\u{0308}') {
            continue;
        }
        s.push(c);
    }
    let s: String = unicode_normalization::UnicodeNormalization::nfc(s.as_str()).collect();
    let s = s
        .replace('ⁱ', "")
        .replace('⁻', "")
        .replace('-', "")
        .trim()
        .to_lowercase();
    if s.is_empty() {
        return String::new();
    }
    let deva = sanscript::transliterate(&s, sanscript::Scheme::Iast, sanscript::Scheme::Devanagari);
    let mut out = deva.replace('ँ', "ं");
    if out.ends_with('ः') {
        // keep visarga
    } else if out.ends_with("स्") {
        out = format!("{}ः", &out[..out.len() - "स्".len()]);
    }
    out
}

fn clean_vedaweb_root_to_deva(raw_lem: &str) -> String {
    let s = raw_lem.trim().trim_start_matches('√').trim();
    let token = s.split_whitespace().next().unwrap_or("");
    if token.is_empty() {
        return String::new();
    }
    let cleaned: String = token
        .chars()
        .filter(|c| !c.is_ascii_digit() && !matches!(c, 'ⁱ' | '⁻' | '-' | '*' | '?'))
        .collect();
    if cleaned.is_empty() {
        return String::new();
    }
    let mut deva =
        sanscript::transliterate(&cleaned, sanscript::Scheme::Iast, sanscript::Scheme::Devanagari);
    // Append virāma if root ends in bare consonant letter (like "gam" -> "गम्")
    if let Some(last) = deva.chars().last() {
        if ('\u{0915}'..='\u{0939}').contains(&last) && !cleaned.ends_with('a') {
            deva.push('\u{094D}');
        }
    }
    deva
}

fn load_vedaweb_prior(vedaweb_dir: &Path) -> HashMap<String, VedawebEntry> {
    let mut pos_counts: HashMap<String, HashMap<String, usize>> = HashMap::new();
    let mut root_counts: HashMap<String, HashMap<String, usize>> = HashMap::new();
    if !vedaweb_dir.is_dir() {
        return HashMap::new();
    }
    let re_vw = Regex::new(r"(?s)<details[^>]*><summary>Vedaweb annotation</summary>(.*?)</details>").unwrap();
    for entry in WalkDir::new(vedaweb_dir).into_iter().filter_map(|e| e.ok()) {
        if !entry.file_type().is_file() {
            continue;
        }
        if entry.path().extension().and_then(|s| s.to_str()) != Some("md") {
            continue;
        }
        let Ok(txt) = fs::read_to_string(entry.path()) else {
            continue;
        };
        let Some(cap) = re_vw.captures(&txt) else {
            continue;
        };
        let body = &cap[1];
        let Some(m_idx) = body.find("**Morph**") else {
            continue;
        };
        let morph_sec = &body[m_idx + "**Morph**".len()..];
        for blk in morph_sec.split("\n\n") {
            let lines: Vec<&str> = blk
                .lines()
                .map(|l| l.trim())
                .filter(|l| !l.is_empty())
                .collect();
            if lines.is_empty() || !lines[0].contains('←') {
                continue;
            }
            let mut sp = lines[0].splitn(2, '←');
            let surf_iast = sp.next().unwrap_or("").trim();
            let rest = sp.next().unwrap_or("").trim();
            let (raw_lem, raw_pos) = if let Some(lp) = rest.rfind('(') {
                (
                    rest[..lp].trim(),
                    rest[lp + 1..].trim_end_matches(|c| c == ')' || c == ' '),
                )
            } else {
                (rest, "")
            };
            let morph = lines.get(1).copied().unwrap_or("");
            let has_case = morph.contains("case:");
            let surf_deva = clean_vedaweb_iast_to_deva(surf_iast);
            if surf_deva.is_empty() || !is_devanagari(&surf_deva) {
                continue;
            }
            let kind = if raw_pos == "root" || (raw_pos == "UNK_TYPE" && raw_lem.starts_with('√')) {
                let rt = clean_vedaweb_root_to_deva(raw_lem);
                if !rt.is_empty() {
                    *root_counts
                        .entry(surf_deva.clone())
                        .or_default()
                        .entry(rt)
                        .or_insert(0) += 1;
                }
                if has_case {
                    "root_participle"
                } else {
                    "root_verb"
                }
            } else if raw_pos == "nominal stem" || raw_pos == "UNK_TYPE" {
                "nominal"
            } else if raw_pos == "pronoun" {
                "pronoun"
            } else if raw_pos == "invariable" {
                "invariable"
            } else {
                raw_pos
            };
            *pos_counts
                .entry(surf_deva)
                .or_default()
                .entry(kind.to_string())
                .or_insert(0) += 1;
        }
    }
    let mut out = HashMap::with_capacity(pos_counts.len());
    for (surf, cnts) in pos_counts {
        let dom_pos = cnts
            .into_iter()
            .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
            .map(|(k, _)| k)
            .unwrap_or_default();
        let stems = if let Some(rc) = root_counts.remove(&surf) {
            let mut v: Vec<(String, usize)> = rc.into_iter().collect();
            v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            v.into_iter().take(2).map(|(r, _)| r).collect()
        } else {
            Vec::new()
        };
        out.insert(surf, VedawebEntry { pos: dom_pos, stems });
    }
    out
}

fn known_avyayas() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| {
        [
            "च", "वा", "इव", "मे", "नः", "वः", "स्म", "घ", "ह", "सीम्", "ईम्", "अह", "त्व", "स्व",
            "प्र", "परा", "अप", "सम्", "सं", "अनु", "अव", "निः", "निर्", "निस्", "दुः", "दुर्", "दुस्",
            "वि", "आ", "नि", "अधि", "अपि", "अति", "सु", "उत्", "अभि", "प्रति", "परि", "उप",
            "इत्", "उ", "ओ", "ऐ", "आः", "उत", "उता", "एव", "एवा", "एवम्", "अथ", "अथो", "अथा", "न", "मा", "नु",
            "नू", "हि", "तु", "खलु", "किल्", "किल", "ननु", "वाव", "इति", "इह", "तत्र", "यत्र",
            "अत्र", "कुत्र", "विश्वत्र", "अन्यत्र", "सर्वत्र", "एकत्र", "उभयत्र", "तथा", "यथा", "कथा",
            "इत्था", "अन्यथा", "सर्वथा", "उभयथा", "तदा", "यदा", "कदा", "सदा", "सर्वदा", "एकदा",
            "इदानीम्", "तदानीम्", "अद्य", "श्वः", "ह्यः", "सद्यः", "सपदि", "सह", "साकम्", "सार्धम्",
            "सत्रा", "विना", "नाना", "अधः", "पुरः", "परः", "उपरि", "अन्तः", "बहिः", "पुनः", "प्राक्",
            "प्रत्यक्", "उदक्", "सम्यक्", "तिर्यक्", "विश्वक्", "सचा", "मिथः", "मुहुः", "मक्षु",
            "स्वः", "स्वर्", "भुवः", "भूः", "स्वाहा", "वषट्", "स्वधा", "वौषट्", "श्रौषट्", "वेत्",
            "हन्त", "अरे", "बट्", "बत", "अद्धा", "मनाक्", "ईषत्", "पृथक्", "किम्", "कथम्", "कुतः",
            "ततः", "यतः", "अतः", "इतः", "आत्", "अध", "अधा", "अभिः", "समया", "निकषा", "अभितः",
            "परितः", "उभयतः", "सर्वतः", "विश्वतः", "अग्रतः", "पृष्ठतः", "दक्षिणतः", "उत्तरतः", "अधस्तात्",
            "पुरस्तात्", "उपरिष्टात्", "पश्चात्", "अवस्तात्", "आरात्", "तस्मात्", "कच्चित्", "चत्", "श्वित्",
            "भूयः", "तूर्णि", "आशु", "मृषा", "साध्व्", "ऋते", "तूष्णीम्", "जातु", "श्वश्वत्", "शश्वत्",
            "युगपत्", "सकृत्", "द्विः", "त्रिः", "चतुः", "सप्तकृत्वः", "पञ्चकृत्वः", "उच्चैः", "नीचैः", "शनैः",
            "कामम्", "प्रातः", "सायम्", "दोषा", "नक्तम्", "दिवा", "चिरम्", "सुष्ठु", "दुष्ठु",
        ]
        .into_iter()
        .collect()
    })
}

fn enclitic_particles() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| {
        [
            "च", "वा", "इव", "मे", "नः", "वः", "स्म", "घ", "ह", "सीम्", "ईम्", "अह", "त्व", "स्व",
        ]
        .into_iter()
        .collect()
    })
}

fn common_mono_dhatus() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| {
        [
            "अद्", "अस्", "इ", "ऋ", "कृ", "दा", "धा", "नु", "नी", "पा", "भू",
            "मा", "या", "रा", "वा", "वी", "सू", "हा", "हि", "हु", "हू", "हे",
        ]
        .into_iter()
        .collect()
    })
}

fn irregular_surface_to_stem() -> &'static HashMap<&'static str, &'static str> {
    static M: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    M.get_or_init(|| {
        [
            ("अहम्", "अस्मद्"), ("आवाम्", "अस्मद्"), ("वयम्", "अस्मद्"),
            ("माम्", "अस्मद्"), ("मा", "अस्मद्"), ("आवयोः", "अस्मद्"), ("अस्मान्", "अस्मद्"), ("नः", "अस्मद्"),
            ("मया", "अस्मद्"), ("आवाभ्याम्", "अस्मद्"), ("अस्माभिः", "अस्मद्"),
            ("मह्यम्", "अस्मद्"), ("मे", "अस्मद्"), ("अस्मभ्यम्", "अस्मद्"),
            ("मत्", "अस्मद्"), ("मत्तः", "अस्मद्"), ("अस्मत्", "अस्मद्"),
            ("मम", "अस्मद्"), ("अस्माकम्", "अस्मद्"), ("अस्माक", "अस्मद्"),
            ("मयि", "अस्मद्"), ("अस्मासु", "अस्मद्"), ("अस्मे", "अस्मद्"),
            ("त्वम्", "युष्मद्"), ("युवाम्", "युष्मद्"), ("यूयम्", "युष्मद्"),
            ("त्वाम्", "युष्मद्"), ("त्वा", "युष्मद्"), ("युवयोः", "युष्मद्"), ("युवोः", "युष्मद्"), ("युष्मान्", "युष्मद्"), ("वः", "युष्मद्"),
            ("त्वया", "युष्मद्"), ("त्वाया", "युष्मद्"), ("युवाभ्याम्", "युष्मद्"), ("युष्माभिः", "युष्मद्"),
            ("तुभ्यम्", "युष्मद्"), ("ते", "युष्मद्"), ("युष्मभ्यम्", "युष्मद्"),
            ("त्वत्", "युष्मद्"), ("युष्मत्", "युष्मद्"),
            ("तव", "युष्मद्"), ("युष्माकम्", "युष्मद्"), ("युष्माक", "युष्मद्"),
            ("त्वयि", "युष्मद्"), ("युष्मासु", "युष्मद्"), ("युष्मे", "युष्मद्"),
            ("सः", "तद्"), ("स", "तद्"), ("सा", "तद्"), ("तत्", "तद्"),
            ("तम्", "तद्"), ("ताम्", "तद्"), ("तौ", "तद्"), ("तेन", "तद्"), ("तया", "तद्"),
            ("ताभ्याम्", "तद्"), ("तस्मै", "तद्"), ("तस्यै", "तद्"), ("तस्मात्", "तद्"),
            ("तस्य", "तद्"), ("तस्याः", "तद्"), ("तयोः", "तद्"), ("तस्मिन्", "तद्"), ("तस्याम्", "तद्"),
            ("ताः", "तद्"), ("तान्", "तद्"), ("तानि", "तद्"), ("ताभिः", "तद्"), ("ताभ्यः", "तद्"),
            ("तासाम्", "तद्"), ("तासु", "तद्"), ("तेषाम्", "तद्"), ("तेषु", "तद्"),
            ("तेभ्यः", "तद्"), ("तेभिः", "तद्"), ("तैः", "तद्"),
            ("स्यः", "त्यद्"), ("स्या", "त्यद्"), ("त्यत्", "त्यद्"), ("त्यम्", "त्यद्"), ("त्याः", "त्यद्"), ("त्या", "त्यद्"),
            ("यः", "यद्"), ("या", "यद्"), ("यत्", "यद्"), ("यम्", "यद्"), ("याम्", "यद्"), ("यौ", "यद्"), ("ये", "यद्"),
            ("येन", "यद्"), ("यया", "यद्"), ("याभ्याम्", "यद्"), ("यस्मै", "यद्"), ("यस्यै", "यद्"), ("यस्मात्", "यद्"),
            ("यस्य", "यद्"), ("यस्याः", "यद्"), ("ययोः", "यद्"), ("यस्मिन्", "यद्"), ("यस्याम्", "यद्"),
            ("याः", "यद्"), ("यान्", "यद्"), ("यानि", "यद्"), ("याभिः", "यद्"), ("याभ्यः", "यद्"),
            ("यासाम्", "यद्"), ("यासु", "यद्"), ("येषाम्", "यद्"), ("येषु", "यद्"),
            ("येभ्यः", "यद्"), ("येभिः", "यद्"), ("यैः", "यद्"),
            ("एषः", "एतद्"), ("एष", "एतद्"), ("एषा", "एतद्"), ("एतत्", "एतद्"),
            ("एतम्", "एतद्"), ("एताम्", "एतद्"), ("एतौ", "एतद्"), ("एते", "एतद्"), ("एतेन", "एतद्"), ("एतया", "एतद्"),
            ("एताभ्याम्", "एतद्"), ("एतस्मै", "एतद्"), ("एतस्यै", "एतद्"), ("एतस्मात्", "एतद्"),
            ("एतस्य", "एतद्"), ("एतस्याः", "एतद्"), ("एतयोः", "एतद्"), ("एतस्मिन्", "एतद्"), ("एतस्याम्", "एतद्"),
            ("एताः", "एतद्"), ("एतान्", "एतद्"), ("एतानि", "एतद्"), ("एताभिः", "एतद्"), ("एताभ्यः", "एतद्"),
            ("एतासाम्", "एतद्"), ("एतासु", "एतद्"), ("एतेषाम्", "एतद्"), ("एतेषु", "एतद्"),
            ("एतेभ्यः", "एतद्"), ("एतेभिः", "एतद्"), ("एतैः", "एतद्"),
            ("अयम्", "इदम्"), ("इयम्", "इदम्"), ("इदम्", "इदम्"),
            ("इमम्", "इदम्"), ("इमाम्", "इदम्"), ("इमौ", "इदम्"), ("इमे", "इदम्"), ("इमाः", "इदम्"), ("इमान्", "इदम्"), ("इमानि", "इदम्"),
            ("अनेन", "इदम्"), ("अनया", "इदम्"), ("आभ्याम्", "इदम्"), ("अस्मै", "इदम्"), ("अस्यै", "इदम्"),
            ("अस्मात्", "इदम्"), ("अस्य", "इदम्"), ("अस्याः", "इदम्"), ("अनयोः", "इदम्"), ("अयोः", "इदम्"),
            ("अस्मिन्", "इदम्"), ("अस्याम्", "इदम्"), ("आभिः", "इदम्"), ("आभ्यः", "इदम्"), ("आसाम्", "इदम्"), ("आसु", "इदम्"),
            ("एभिः", "इदम्"), ("एभ्यः", "इदम्"), ("एषाम्", "इदम्"), ("एषु", "इदम्"),
            ("असौ", "अदस्"), ("अदः", "अदस्"),
            ("अमुम्", "अदस्"), ("अमूम्", "अदस्"), ("अमू", "अदस्"), ("अमी", "अदस्"), ("अमून्", "अदस्"), ("अमूनि", "अदस्"), ("अमूः", "अदस्"),
            ("अमुना", "अदस्"), ("अमुया", "अदस्"), ("अमूभ्याम्", "अदस्"), ("अमीभिः", "अदस्"), ("अमूभिः", "अदस्"),
            ("अमुष्मै", "अदस्"), ("अमुष्यै", "अदस्"), ("अमुष्मात्", "अदस्"), ("अमुष्याः", "अदस्"), ("अमुष्य", "अदस्"),
            ("अमुयोः", "अदस्"), ("अमुष्मिन्", "अदस्"), ("अमुष्याम्", "अदस्"), ("अमीभ्यः", "अदस्"), ("अमूभ्यः", "अदस्"),
            ("अमीषाम्", "अदस्"), ("अमूषाम्", "अदस्"), ("अमीषु", "अदस्"), ("अमूषु", "अदस्"),
            ("कः", "किम्"), ("का", "किम्"), ("किम्", "किम्"), ("कम्", "किम्"), ("काम्", "किम्"), ("कौ", "किम्"), ("के", "किम्"),
            ("केन", "किम्"), ("कया", "किम्"), ("काभ्याम्", "किम्"), ("कस्मै", "किम्"), ("कस्यै", "किम्"), ("कस्मात्", "किम्"),
            ("कस्य", "किम्"), ("कस्याः", "किम्"), ("कयोः", "किम्"), ("कस्मिन्", "किम्"), ("कस्याम्", "किम्"),
            ("काः", "किम्"), ("कान्", "किम्"), ("कानि", "किम्"), ("काभिः", "किम्"), ("काभ्यः", "किम्"), ("कासाम्", "किम्"), ("कासु", "किम्"),
            ("केभ्यः", "किम्"), ("केभिः", "किम्"), ("कैः", "किम्"), ("केषाम्", "किम्"), ("केषु", "किम्"), ("कत्", "किम्"),
            ("आपः", "अप्"), ("अपः", "अप्"), ("अद्भिः", "अप्"), ("अद्भ्यः", "अप्"), ("अद्भ्याम्", "अप्"), ("अपाम्", "अप्"), ("अप्सु", "अप्"),
            ("गौः", "गो"), ("गाम्", "गो"), ("गावः", "गो"), ("गावौ", "गो"), ("गवा", "गो"), ("गवे", "गो"), ("गोः", "गो"), ("गवि", "गो"),
            ("गवोः", "गो"), ("गवाम्", "गो"), ("गोभिः", "गो"), ("गोभ्यः", "गो"), ("गोभ्याम्", "गो"), ("गोषु", "गो"), ("गाः", "गो"), ("गोनाम्", "गो"),
            ("द्यौः", "दिव्"), ("द्याम्", "दिव्"), ("द्यावः", "दिव्"), ("द्यावा", "दिव्"), ("दिवः", "दिव्"), ("दिवा", "दिव्"),
            ("दिवे", "दिव्"), ("दिवि", "दिव्"), ("द्युः", "दिव्"), ("द्युभिः", "दिव्"), ("द्युभ्यः", "दिव्"), ("द्युषु", "दिव्"), ("दिवाम्", "दिव्"),
            ("नौः", "नौ"), ("नावम्", "नौ"), ("नावः", "नौ"), ("नावा", "नौ"), ("नावे", "नौ"), ("नावि", "नौ"), ("नौभिः", "नौ"), ("नौषु", "नौ"),
            ("पन्थाः", "पथिन्"), ("पन्थाम्", "पथिन्"), ("पन्थानम्", "पथिन्"), ("पन्थानौ", "पथिन्"), ("पन्थानः", "पथिन्"),
            ("पथः", "पथिन्"), ("पथा", "पथिन्"), ("पथे", "पथिन्"), ("पथि", "पथिन्"), ("पथोः", "पथिन्"), ("पथाम्", "पथिन्"),
            ("पथिभिः", "पथिन्"), ("पथिभ्यः", "पथिन्"), ("पथिषु", "पथिन्"),
            ("अहः", "अहन्"), ("अह्ना", "अहन्"), ("अह्ने", "अहन्"), ("अह्नः", "अहन्"), ("अह्नि", "अहन्"), ("अहनि", "अहन्"),
            ("अहानि", "अहन्"), ("अहा", "अहन्"), ("अहोभिः", "अहन्"), ("अहोभ्यः", "अहन्"), ("अहःसु", "अहन्"), ("अह्नाम्", "अहन्"),
            ("अक्षि", "अक्षि"), ("अक्षिणी", "अक्षि"), ("अक्ष्णा", "अक्षि"), ("अक्ष्णे", "अक्षि"), ("अक्ष्णः", "अक्षि"), ("अक्ष्णि", "अक्षि"),
            ("अक्ष्णोः", "अक्षि"), ("अक्ष्णाम्", "अक्षि"), ("अक्षिभिः", "अक्षि"), ("अक्षिभ्यः", "अक्षि"), ("अक्षिभ्याम्", "अक्षि"), ("अक्ष्योः", "अक्षि"),
            ("अस्थि", "अस्थि"), ("अस्थ्ना", "अस्थि"), ("अस्थ्ने", "अस्थि"), ("अस्थ्नः", "अस्थि"), ("अस्थ्नि", "अस्थि"),
            ("अस्थीनि", "अस्थि"), ("अस्था", "अस्थि"), ("अस्थ्नाम्", "अस्थि"), ("अस्थिभिः", "अस्थि"), ("अस्थिभ्यः", "अस्थि"),
            ("दधि", "दधि"), ("दध्ना", "दधि"), ("दध्ने", "दधि"), ("दध्नः", "दधि"), ("दध्नि", "दधि"),
            ("श्वः", "श्वन्"), ("श्वा", "श्वन्"), ("श्वानम्", "श्वन्"), ("शुनः", "श्वन्"), ("शुना", "श्वन्"), ("शुने", "श्वन्"), ("शुनि", "श्वन्"), ("शुनाम्", "श्वन्"),
            ("युवा", "युवन्"), ("युवानम्", "युवन्"), ("युवानः", "युवन्"), ("यूनः", "युवन्"), ("यूना", "युवन्"), ("यूने", "युवन्"), ("यूनी", "युवन्"), ("यूनाम्", "युवन्"),
            ("मघवा", "मघवन्"), ("मघवानम्", "मघवन्"), ("मघवानः", "मघवन्"), ("मघोनः", "मघवन्"), ("मघोना", "मघवन्"), ("मघोने", "मघवन्"), ("मघवद्भिः", "मघवन्"),
        ]
        .into_iter()
        .collect()
    })
}

fn slp_dhatu_canonical() -> &'static HashMap<&'static str, &'static str> {
    static M: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    M.get_or_init(|| {
        [
            ("BU", "भू"), ("kf", "कृ"), ("as", "अस्"), ("DA", "धा"), ("dA", "दा"),
            ("pA", "पा"), ("i", "इ"), ("ik", "इ"), ("in", "इ"), ("gam", "गम्"),
            ("han", "हन्"), ("brU", "ब्रू"), ("vac", "वच्"), ("dfS", "दृश्"), ("sTA", "स्था"),
            ("sad", "सद्"), ("jan", "जन्"), ("man", "मन्"), ("yaj", "यज्"), ("hu", "हु"),
            ("yu", "यु"), ("yuj", "युज्"), ("vid", "विद्"), ("vfd", "वृध्"), ("vfD", "वृध्"),
            ("vf", "वृ"), ("vft", "वृत्"), ("sfj", "सृज्"), ("sf", "सृ"), ("stf", "स्तृ"),
            ("stu", "स्तु"), ("Sru", "श्रु"), ("Sak", "शक्"), ("Sam", "शम्"), ("Sas", "शंस्"),
            ("SaMs", "शंस्"), ("su", "सु"), ("sU", "सू"), ("pU", "पू"), ("vah", "वह्"),
            ("vas", "वस्"), ("vA", "वा"), ("ji", "जि"), ("nI", "नी"), ("BI", "भी"),
            ("rA", "रा"), ("rAD", "राध्"), ("raB", "रभ्"), ("laB", "लभ्"), ("tap", "तप्"),
            ("tan", "तन्"), ("tyaj", "त्यज्"), ("pfc", "पृच्"), ("pf", "पृ"), ("pF", "पॄ"),
            ("gfh", "गृह्"), ("grah", "ग्रह्"), ("svap", "स्वप्"), ("jAgf", "जागृ"), ("cakz", "चक्ष्"),
            ("KAd", "खाद्"), ("f", "ऋ"), ("fc", "अर्च्"), ("fj", "अर्ज्"), ("arD", "ऋध्"),
            ("fD", "ऋध्"), ("Ap", "आप्"), ("IS", "ईश्"), ("Ikz", "ईक्ष्"), ("Ir", "ईर्"),
            ("uh", "ऊह्"), ("ruh", "रुह्"), ("rud", "रुद्"), ("ruc", "रुच्"), ("rih", "रिह्"),
            ("lih", "लिह्"), ("dah", "दह्"), ("du", "दु"), ("duh", "दुह्"), ("druh", "द्रुह्"),
            ("muh", "मुह्"), ("sah", "सह्"), ("mih", "मिह्"), ("sruc", "स्रु"), ("sru", "स्रु"),
            ("plu", "प्लु"), ("dru", "द्रु"), ("cyu", "च्यु"), ("Svi", "श्वि"), ("hve", "ह्वे"),
            ("hU", "हू"), ("kram", "क्रम्"), ("nam", "नम्"), ("ram", "रम्"), ("yam", "यम्"),
            ("dam", "दम्"), ("kzam", "क्षम्"), ("pAc", "पच्"), ("pac", "पच्"), ("pat", "पत्"),
            ("ad", "अद्"), ("pad", "पद्"), ("mad", "मद्"), ("nad", "नद्"), ("vad", "वद्"),
            ("Cid", "छिद्"), ("Bid", "भिद्"), ("nud", "नुद्"), ("tud", "तुद्"), ("rudh", "रुध्"),
            ("ruD", "रुध्"), ("buD", "बुध्"), ("yuD", "युध्"), ("kuD", "क्रुध्"), ("kruD", "क्रुध्"),
            ("kzuD", "क्षुध्"), ("SuD", "शुध्"), ("siD", "सिध्"), ("sAD", "साध्"), ("bAD", "बाध्"),
            ("spfd", "स्पर्ध्"), ("spfD", "स्पर्ध्"), ("spfS", "स्पृश्"), ("dfp", "दृप्"), ("tfp", "तृप्"),
            ("sarp", "सृप्"), ("sfp", "सृप्"), ("klp", "कॢप्"), ("kxp", "कॢप्"),
        ]
        .into_iter()
        .collect()
    })
}

fn dhatu_slp_to_deva(d_slp: &str) -> String {
    if let Some(&c) = slp_dhatu_canonical().get(d_slp) {
        return c.to_string();
    }
    slp_to_deva(d_slp)
}

fn productive_krts() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| {
        [
            "kta", "ktavatu~", "Satf~", "SAnac", "tavya", "tavya~t", "anIyar",
            "yat", "Ryat", "kyap", "tfc", "tfn", "ktic", "ktin", "lyuw",
            "kvasu~", "kAnac", "ktvA", "tumun", "lyap", "Ra", "Rvul", "tf", "in",
            "izWan", "Iyasun",
        ]
        .into_iter()
        .collect()
    })
}

fn restore_candrabindu(orig: &str, resolved: &str) -> String {
    if !orig.contains('ँ') || !resolved.contains('ं') {
        return resolved.to_string();
    }
    let o_chars: Vec<char> = orig.chars().collect();
    let mut r_chars: Vec<char> = resolved.chars().collect();
    for (i, &ch) in o_chars.iter().enumerate() {
        if i >= r_chars.len() {
            break;
        }
        if ch == 'ँ' && r_chars[i] == 'ं' {
            r_chars[i] = 'ँ';
        } else if ch != r_chars[i] && ch != 'ं' {
            break;
        }
    }
    r_chars.into_iter().collect()
}

fn slp_variants(slp: &str) -> Vec<String> {
    let mut out = vec![slp.to_string()];
    if let Some(stem) = slp.strip_suffix('H') {
        out.push(format!("{stem}s"));
        out.push(format!("{stem}r"));
    } else if let Some(stem) = slp.strip_suffix('M') {
        out.push(format!("{stem}m"));
    } else if let Some(stem) = slp.strip_suffix('d') {
        out.push(format!("{stem}t"));
    } else if let Some(stem) = slp.strip_suffix('q') {
        out.push(format!("{stem}w"));
    }
    if slp.contains('M') {
        let bases = out.clone();
        for base in bases {
            let b = super::kosha::restore_homorganic_nasals_slp(&base).replace('M', "m");
            out.push(b.clone());
            if b != base {
                out.push(base.replace('M', "n"));
                out.push(base.replace('M', "m"));
            }
        }
    }
    let mut uniq = Vec::new();
    let mut seen = HashSet::new();
    for v in out {
        if seen.insert(v.clone()) {
            uniq.push(v);
        }
    }
    uniq
}

fn vedic_alias_slps(slp: &str) -> Vec<String> {
    let mut aliases = Vec::new();
    if let Some(s) = slp.strip_suffix("AsaH") {
        aliases.push(format!("{s}AH"));
    }
    if let Some(s) = slp.strip_suffix("eBiH") {
        aliases.push(format!("{s}EH"));
    }
    if slp.contains('L') {
        aliases.push(slp.replace('L', "q"));
    }
    if slp.contains("gfB") {
        aliases.push(slp.replace("gfB", "gfh"));
    }
    if slp.ends_with("masi") && slp.len() > 4 {
        aliases.push(format!("{}maH", &slp[..slp.len() - 4]));
    }
    if slp.ends_with('A') && slp.len() > 2 {
        aliases.push(format!("{}O", &slp[..slp.len() - 1]));
        aliases.push(format!("{}Ani", &slp[..slp.len() - 1]));
    }
    if slp.ends_with('I') && slp.len() > 2 {
        aliases.push(format!("{}Ini", &slp[..slp.len() - 1]));
    }
    if slp.ends_with('U') && slp.len() > 2 {
        aliases.push(format!("{}Uni", &slp[..slp.len() - 1]));
    }
    static RE_IY: OnceLock<Regex> = OnceLock::new();
    static RE_UV: OnceLock<Regex> = OnceLock::new();
    if slp.contains("iy") {
        let r = RE_IY.get_or_init(|| Regex::new(r"iy([aAoOeEi])").unwrap());
        let rep = r.replace_all(slp, "y$1").into_owned();
        if rep != slp {
            aliases.push(rep);
        }
    }
    if slp.contains("uv") {
        let r = RE_UV.get_or_init(|| Regex::new(r"uv([aAoOeEi])").unwrap());
        let rep = r.replace_all(slp, "v$1").into_owned();
        if rep != slp {
            aliases.push(rep);
        }
    }
    if ["utA", "evA", "aTA", "adyA", "yaTA", "taTA", "smA"]
        .iter()
        .any(|s| slp.ends_with(s))
    {
        aliases.push(format!("{}a", &slp[..slp.len() - 1]));
    }
    aliases
}

#[derive(Clone, Debug)]
struct SurfaceCandidate {
    pos: &'static str, // "nominal", "avyaya", "tinanta"
    stem_deva: String,
    source_tier: i32,
    can_be_voc: bool,
    only_voc: bool,
    stem_slp: String,
}

#[derive(Clone, Debug)]
struct NormalizedPada {
    us_form: String,
    hyph_bare: String,
    clean_bare: String,
    marks: Vec<String>,
    is_unaccented: bool,
}

fn apply_us_marks_to_hyph(hyph_bare: &str, flat_marks: &[String]) -> String {
    if flat_marks.is_empty() || flat_marks.iter().all(|m| m.is_empty()) {
        return hyph_bare.to_string();
    }
    let mut rendered = Vec::new();
    let mut idx = 0usize;
    for part in hyph_bare.split('-') {
        if part.is_empty() {
            continue;
        }
        let k = fast_scan_deva_syllables(part).len();
        let end = (idx + k).min(flat_marks.len());
        let sub = &flat_marks[idx..end];
        idx = end;
        rendered.push(fast_apply_us_marks(part, sub));
    }
    rendered.join("-")
}

fn normalize_us_pada(raw_form: &str) -> Option<NormalizedPada> {
    let cleaned = raw_form
        .replace('\u{200D}', "")
        .replace('\u{200C}', "")
        .trim()
        .to_string();
    if cleaned.is_empty() || !is_devanagari(&cleaned) {
        return None;
    }
    let hyph_bare = strip_all_accents(&cleaned);
    let clean_bare = hyph_bare.replace('-', "");
    if clean_bare.is_empty() {
        return None;
    }
    let mut marks: Vec<String> = Vec::new();
    for part in cleaned.split('-') {
        if part.is_empty() {
            continue;
        }
        for (_, _, mks) in fast_scan_deva_syllables(part) {
            if mks.contains(US_SVARITA) {
                marks.push("S".to_string());
            } else if mks.contains(US_UDATTA) {
                marks.push("U".to_string());
            } else {
                marks.push(String::new());
            }
        }
    }
    let is_unaccented = marks.iter().all(|m| m.is_empty());
    let us_form = apply_us_marks_to_hyph(&hyph_bare, &marks);
    Some(NormalizedPada {
        us_form,
        hyph_bare,
        clean_bare,
        marks,
        is_unaccented,
    })
}

fn strip_enclitic_iva(npada: NormalizedPada) -> NormalizedPada {
    let parts: Vec<&str> = npada.hyph_bare.split('-').collect();
    if parts.len() < 2
        || *parts.last().unwrap() != "इव"
        || npada.marks.len() <= 2
        || !npada.marks[npada.marks.len() - 2..].iter().all(|m| m.is_empty())
    {
        return npada;
    }
    let prefix_hyph = parts[..parts.len() - 1].join("-");
    if prefix_hyph.is_empty() {
        return npada;
    }
    let prefix_marks = npada.marks[..npada.marks.len() - 2].to_vec();
    let us_form = apply_us_marks_to_hyph(&prefix_hyph, &prefix_marks);
    let is_unaccented = prefix_marks.iter().all(|m| m.is_empty());
    NormalizedPada {
        us_form,
        clean_bare: prefix_hyph.replace('-', ""),
        hyph_bare: prefix_hyph,
        marks: prefix_marks,
        is_unaccented,
    }
}

fn heuristic_nominal_stem(norm_deva: &str) -> String {
    if norm_deva.chars().count() <= 3 {
        return norm_deva.to_string();
    }
    let slp = deva_to_slp(norm_deva);
    let rules: &[(&str, &str)] = &[
        ("AnAm", "a"), ("InAm", "i"), ("UnAm", "u"), ("FnAm", "f"),
        ("eByaH", "a"), ("AByaH", "A"), ("iByaH", "i"), ("uByaH", "u"),
        ("AByAm", "a"), ("iByAm", "i"), ("uByAm", "u"),
        ("eBiH", "a"), ("ABiH", "A"), ("iBiH", "i"), ("uBiH", "u"),
        ("ezu", "a"), ("Asu", "A"), ("izu", "i"), ("uzu", "u"),
        ("AsaH", "a"), ("Aya", "a"), ("aye", "i"), ("asya", "a"), ("ena", "a"), ("eRa", "a"),
        ("EH", "a"), ("At", "a"), ("An", "a"), ("Ani", "a"),
        ("as", "as"), ("aH", "a"), ("am", "a"),
    ];
    for &(suf, rep) in rules {
        if let Some(stem) = slp.strip_suffix(suf) {
            if stem.len() >= 2 {
                return slp_to_deva(&format!("{stem}{rep}"));
            }
        }
    }
    norm_deva.to_string()
}

fn is_sup_compound_end(s: &str) -> bool {
    matches!(s, "भिः" | "भ्यः" | "भ्याम्" | "सु" | "षु")
}

struct MorphResolver {
    vedaweb: HashMap<String, VedawebEntry>,
    vyakarana: Vyakarana,
    derive_cache: HashMap<(String, String), Vec<String>>,
    cand_cache: HashMap<(String, bool), Vec<SurfaceCandidate>>,
    stem_support: HashMap<String, usize>,
    dhatu_support: HashMap<String, usize>,
}

impl MorphResolver {
    fn new(vedaweb: HashMap<String, VedawebEntry>) -> Self {
        Self {
            vedaweb,
            vyakarana: Vyakarana::new(),
            derive_cache: HashMap::new(),
            cand_cache: HashMap::new(),
            stem_support: HashMap::new(),
            dhatu_support: HashMap::new(),
        }
    }

    fn derive_krdanta_stems(
        &mut self,
        dhatu_text: &str,
        dhatu: &vidyut_prakriya::args::Dhatu,
        krt: vidyut_prakriya::args::Krt,
    ) -> Vec<String> {
        let key = (dhatu_text.to_string(), krt.as_str().to_string());
        if let Some(v) = self.derive_cache.get(&key) {
            return v.clone();
        }
        let args = Krdanta::new(dhatu.clone(), krt);
        let prakriyas = self.vyakarana.derive_krdantas(&args);
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for p in prakriyas {
            let t = p.text();
            if !t.is_empty() && seen.insert(t.clone()) {
                out.push(t);
            }
        }
        self.derive_cache.insert(key, out.clone());
        out
    }

    fn peel_upasarga_tinanta(&self, slp: &str) -> Option<String> {
        let kosha = get_vidyut_kosha()?;
        let prefixes = [
            "prati", "pari", "anu", "aBi", "aDi", "api", "ati", "apa", "ava", "upa",
            "pra", "parA", "sam", "nir", "dur", "vi", "ni", "ut", "A",
        ];
        for pf in prefixes {
            if !slp.starts_with(pf) || slp.len() <= pf.len() + 2 {
                continue;
            }
            let rem = &slp[pf.len()..];
            let mut cands = vec![rem.to_string()];
            if (pf.ends_with('a') || pf.ends_with('A'))
                && rem
                    .chars()
                    .next()
                    .is_some_and(|c| "kgcjtdnpbmyrlvSzsh".contains(c))
            {
                cands.push(format!("a{rem}"));
            }
            for cand in cands {
                for v in slp_variants(&cand) {
                    for e in kosha.get_all(&v) {
                        if let PadaEntry::Tinanta(t) = e {
                            if !matches!(t.lakara(), Lakara::Lot | Lakara::Lit) {
                                return Some(t.dhatu_entry().clean_text().to_string());
                            }
                        }
                    }
                }
            }
        }
        for s_pf in ["praty", "aBy", "aDy", "aty", "vy", "ny", "anv", "sam"] {
            if slp.starts_with(s_pf) && slp.len() > s_pf.len() + 2 {
                let rem = &slp[s_pf.len()..];
                for v in slp_variants(rem) {
                    for e in kosha.get_all(&v) {
                        if let PadaEntry::Tinanta(t) = e {
                            return Some(t.dhatu_entry().clean_text().to_string());
                        }
                    }
                }
            }
        }
        None
    }

    fn sup_padanta_to_stems(&self, padanta_deva: &str) -> Vec<SurfaceCandidate> {
        let lookup = padanta_deva.replace('ँ', "ं");
        if let Some(&st) = irregular_surface_to_stem().get(lookup.as_str()) {
            return vec![SurfaceCandidate {
                pos: "nominal",
                stem_deva: st.to_string(),
                source_tier: 95,
                can_be_voc: false,
                only_voc: false,
                stem_slp: deva_to_slp(st),
            }];
        }
        let raw_cands: Vec<String> = if let Some(base) = lookup.strip_suffix('ः') {
            vec![
                format!("{base}स्"),
                format!("{base}र्"),
                format!("{base}ः"),
                base.to_string(),
            ]
        } else if lookup.ends_with("क्") || lookup.ends_with("ग्") {
            let base = &lookup[..lookup.len() - "क्".len()];
            vec![
                format!("{base}च्"),
                format!("{base}ज्"),
                format!("{base}श्"),
                format!("{base}भ्"),
                format!("{base}प्"),
                lookup.clone(),
            ]
        } else if lookup.ends_with("ट्") || lookup.ends_with("ड्") {
            let base = &lookup[..lookup.len() - "ट्".len()];
            vec![
                format!("{base}ष्"),
                format!("{base}ज्"),
                format!("{base}श्"),
                lookup.clone(),
            ]
        } else if lookup.ends_with("त्") {
            let base = &lookup[..lookup.len() - "त्".len()];
            vec![lookup.clone(), format!("{base}द्"), format!("{base}न्त्")]
        } else if lookup.ends_with("न्") {
            let base = &lookup[..lookup.len() - "न्".len()];
            vec![lookup.clone(), base.to_string()]
        } else {
            vec![lookup.clone()]
        };

        let slp_base = deva_to_slp(&lookup);
        if let Some(kosha) = get_vidyut_kosha() {
            for rc in &raw_cands {
                let rc_slp = deva_to_slp(rc);
                let probes = [
                    format!("{rc_slp}BiH"),
                    format!("{rc_slp}am"),
                    format!("{rc_slp}aH"),
                    format!("{rc_slp}i"),
                    format!("{rc_slp}su"),
                    format!("{slp_base}BiH"),
                ];
                for pb in probes {
                    for v in slp_variants(&pb) {
                        for e in kosha.get_all(&v) {
                            if let PadaEntry::Subanta(s) = e {
                                if let PratipadikaEntry::Basic(_) = s.pratipadika_entry() {
                                    let pe_txt = s.pratipadika_entry().lemma();
                                    let prefix_ok = rc_slp.len() >= 2
                                        && pe_txt.starts_with(&rc_slp[..rc_slp.len() - 1]);
                                    if pe_txt == rc_slp || prefix_ok {
                                        let st_deva = restore_candrabindu(
                                            padanta_deva,
                                            &slp_to_deva(pe_txt),
                                        );
                                        return vec![SurfaceCandidate {
                                            pos: "nominal",
                                            stem_deva: st_deva,
                                            source_tier: 85,
                                            can_be_voc: false,
                                            only_voc: false,
                                            stem_slp: pe_txt.to_string(),
                                        }];
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        let mut chosen = raw_cands[0].clone();
        if let Some(b) = chosen.strip_suffix('ः') {
            chosen = format!("{b}स्");
        }
        chosen = restore_candrabindu(padanta_deva, &chosen);
        let slp = deva_to_slp(&chosen);
        vec![SurfaceCandidate {
            pos: "nominal",
            stem_deva: chosen,
            source_tier: 60,
            can_be_voc: false,
            only_voc: false,
            stem_slp: slp,
        }]
    }

    fn candidates_for_word(&mut self, bare_deva: &str, allow_tinanta: bool) -> Vec<SurfaceCandidate> {
        let cache_key = (bare_deva.to_string(), allow_tinanta);
        if let Some(v) = self.cand_cache.get(&cache_key) {
            return v.clone();
        }
        let norm_deva = bare_deva.replace('ँ', "ं");
        let mut cands: Vec<SurfaceCandidate> = Vec::new();

        if known_avyayas().contains(norm_deva.as_str()) {
            cands.push(SurfaceCandidate {
                pos: "avyaya",
                stem_deva: restore_candrabindu(bare_deva, &norm_deva),
                source_tier: 110,
                can_be_voc: false,
                only_voc: false,
                stem_slp: deva_to_slp(&norm_deva),
            });
            if !matches!(
                norm_deva.as_str(),
                "ते" | "मे" | "नः" | "वः" | "त्वम्" | "तव" | "किम्" | "न"
            ) {
                self.cand_cache.insert(cache_key, cands.clone());
                return cands;
            }
        }

        if let Some(&st) = irregular_surface_to_stem().get(norm_deva.as_str()) {
            cands.push(SurfaceCandidate {
                pos: "nominal",
                stem_deva: st.to_string(),
                source_tier: 105,
                can_be_voc: false,
                only_voc: false,
                stem_slp: deva_to_slp(st),
            });
        }

        let slp_orig = deva_to_slp(&norm_deva);
        if let Some(kosha) = get_vidyut_kosha() {
            let mut entries: Vec<PadaEntry<'static>> = Vec::new();
            for p in slp_variants(&slp_orig) {
                entries.extend(kosha.get_all(&p));
            }
            let mut alias_used = false;
            if entries.is_empty() {
                for al in vedic_alias_slps(&slp_orig) {
                    for p in slp_variants(&al) {
                        entries.extend(kosha.get_all(&p));
                    }
                }
                alias_used = !entries.is_empty();
            }

            if !entries.is_empty() {
                let tier_pen = if alias_used { 5 } else { 0 };
                #[derive(Default)]
                struct StemSlot {
                    tier: i32,
                    vocs: Vec<bool>,
                    neuter_sg: bool,
                    has_core_case: bool,
                }
                let mut by_stem: HashMap<(&'static str, String), StemSlot> = HashMap::new();
                let mut by_dhatu: HashMap<String, Vec<Lakara>> = HashMap::new();

                for e in &entries {
                    match e {
                        PadaEntry::Subanta(s) => match s.pratipadika_entry() {
                            PratipadikaEntry::Basic(b) => {
                                let p_slp = b.pratipadika().text().to_string();
                                let lingas = b.lingas();
                                let is_avy = b.is_avyaya() || (lingas.is_empty() && p_slp == slp_orig);
                                let pos = if is_avy { "avyaya" } else { "nominal" };
                                let is_true_neuter_sg = lingas.contains(&Linga::Napumsaka)
                                    && s.linga() == Linga::Napumsaka
                                    && s.vacana() == Vacana::Eka
                                    && matches!(
                                        s.vibhakti(),
                                        Vibhakti::Prathama | Vibhakti::Dvitiya
                                    );
                                let vib_voc = !is_avy && s.vibhakti() == Vibhakti::Sambodhana;
                                let linga_match = lingas.is_empty() || lingas.contains(&s.linga());
                                let mut tier = (if linga_match { 92 } else { 82 }) - tier_pen;
                                if p_slp == slp_orig
                                    && !lingas.is_empty()
                                    && s.vibhakti() != Vibhakti::Prathama
                                    && !p_slp.ends_with(['s', 'r', 't', 'd', 'n'])
                                {
                                    tier -= 4;
                                }
                                let slot = by_stem.entry((pos, p_slp)).or_default();
                                slot.tier = slot.tier.max(tier);
                                slot.vocs.push(vib_voc);
                                if is_true_neuter_sg {
                                    slot.neuter_sg = true;
                                }
                                if linga_match
                                    && !matches!(
                                        s.vibhakti(),
                                        Vibhakti::Saptami | Vibhakti::Sambodhana
                                    )
                                {
                                    slot.has_core_case = true;
                                }
                            }
                            PratipadikaEntry::Krdanta(k) => {
                                let k_str = k.krt().as_str();
                                let vib_voc = s.vibhakti() == Vibhakti::Sambodhana;
                                if matches!(k_str, "ktvA" | "tumun" | "lyap") {
                                    let slot =
                                        by_stem.entry(("avyaya", slp_orig.clone())).or_default();
                                    slot.tier = slot.tier.max(88 - tier_pen);
                                    slot.vocs.push(false);
                                    slot.has_core_case = true;
                                } else if productive_krts().contains(k_str) {
                                    let derived =
                                        self.derive_krdanta_stems(k.dhatu_text(), k.dhatu(), k.krt());
                                    if let Some(picked) = derived.into_iter().max_by_key(|st| {
                                        let lcp = st
                                            .bytes()
                                            .zip(slp_orig.bytes())
                                            .take_while(|(a, b)| a == b)
                                            .count();
                                        (lcp, -(st.len() as isize))
                                    }) {
                                        let slot =
                                            by_stem.entry(("nominal", picked)).or_default();
                                        slot.tier = slot.tier.max(78 - tier_pen);
                                        slot.vocs.push(vib_voc);
                                        if !matches!(
                                            s.vibhakti(),
                                            Vibhakti::Saptami | Vibhakti::Sambodhana
                                        ) {
                                            slot.has_core_case = true;
                                        }
                                    }
                                }
                            }
                        },
                        PadaEntry::Tinanta(t) if allow_tinanta => {
                            by_dhatu
                                .entry(t.dhatu_entry().clean_text().to_string())
                                .or_default()
                                .push(t.lakara());
                        }
                        PadaEntry::Tinanta(_) => {}
                    }
                }

                let has_lat_tinanta = by_dhatu
                    .values()
                    .any(|tl| tl.iter().any(|&l| l == Lakara::Lat));

                for ((pos, st_slp), info) in by_stem {
                    let st_deva = restore_candrabindu(bare_deva, &slp_to_deva(&st_slp));
                    let mut adj_tier = info.tier;
                    if has_lat_tinanta && pos == "nominal" && !info.has_core_case {
                        adj_tier -= 18;
                    }
                    let can_be_voc = !info.neuter_sg && info.vocs.iter().any(|&v| v);
                    let only_voc =
                        !info.neuter_sg && pos != "avyaya" && !info.vocs.is_empty() && info.vocs.iter().all(|&v| v);
                    cands.push(SurfaceCandidate {
                        pos,
                        stem_deva: st_deva,
                        source_tier: adj_tier,
                        can_be_voc,
                        only_voc,
                        stem_slp: st_slp,
                    });
                }

                for (d_slp, tin_list) in by_dhatu {
                    let good_lak = tin_list.iter().any(|l| {
                        matches!(
                            l,
                            Lakara::Lat | Lakara::Lan | Lakara::Lun | Lakara::VidhiLin | Lakara::Lit
                        )
                    });
                    let d_deva = dhatu_slp_to_deva(&d_slp);
                    let mut tier = (if good_lak { 83 } else { 70 }) - tier_pen;
                    if d_deva.chars().count() <= 1 && !common_mono_dhatus().contains(d_deva.as_str()) {
                        tier -= 12;
                    }
                    cands.push(SurfaceCandidate {
                        pos: "tinanta",
                        stem_deva: d_deva,
                        source_tier: tier,
                        can_be_voc: false,
                        only_voc: false,
                        stem_slp: d_slp,
                    });
                }
            }
        }

        if cands.is_empty() {
            cands.extend(self.fallback_candidates(bare_deva, &slp_orig, allow_tinanta));
        }
        self.cand_cache.insert(cache_key, cands.clone());
        cands
    }

    fn fallback_candidates(
        &mut self,
        bare_deva: &str,
        slp_orig: &str,
        allow_tinanta: bool,
    ) -> Vec<SurfaceCandidate> {
        let norm_deva = bare_deva.replace('ँ', "ं");
        let mut cands = Vec::new();
        if allow_tinanta {
            if let Some(up_rt) = self.peel_upasarga_tinanta(slp_orig) {
                cands.push(SurfaceCandidate {
                    pos: "tinanta",
                    stem_deva: dhatu_slp_to_deva(&up_rt),
                    source_tier: 75,
                    can_be_voc: false,
                    only_voc: false,
                    stem_slp: up_rt,
                });
            }
        }
        if slp_orig.starts_with("an")
            && slp_orig.len() > 4
            && slp_orig
                .as_bytes()
                .get(2)
                .is_some_and(|&b| "aAiIuUfFxXeEoO".contains(b as char))
        {
            let sub_deva = slp_to_deva(&slp_orig[2..]);
            let sub = self.candidates_for_word(&sub_deva, false);
            if let Some(first) = sub.into_iter().find(|c| c.pos == "nominal") {
                cands.push(SurfaceCandidate {
                    pos: "nominal",
                    stem_deva: format!("अन्{}", first.stem_deva),
                    source_tier: 68,
                    can_be_voc: first.can_be_voc,
                    only_voc: first.only_voc,
                    stem_slp: format!("an{}", first.stem_slp),
                });
            }
        } else if slp_orig.starts_with('a') && slp_orig.len() > 3 {
            let rem_slp = &slp_orig[1..];
            if rem_slp.contains("gfB") {
                cands.push(SurfaceCandidate {
                    pos: "tinanta",
                    stem_deva: "ग्रह्".to_string(),
                    source_tier: 72,
                    can_be_voc: false,
                    only_voc: false,
                    stem_slp: "grah".to_string(),
                });
            } else {
                let sub_deva = slp_to_deva(rem_slp);
                let sub = self.candidates_for_word(&sub_deva, true);
                for sc in sub {
                    if sc.pos == "tinanta" && allow_tinanta {
                        cands.push(SurfaceCandidate {
                            pos: "tinanta",
                            stem_deva: sc.stem_deva,
                            source_tier: 70,
                            can_be_voc: false,
                            only_voc: false,
                            stem_slp: sc.stem_slp,
                        });
                        break;
                    }
                    if sc.pos == "nominal" {
                        cands.push(SurfaceCandidate {
                            pos: "nominal",
                            stem_deva: format!("अ{}", sc.stem_deva),
                            source_tier: 65,
                            can_be_voc: sc.can_be_voc,
                            only_voc: sc.only_voc,
                            stem_slp: format!("a{}", sc.stem_slp),
                        });
                        break;
                    }
                }
            }
        }
        if !cands.is_empty() {
            return cands;
        }
        let stem_guess = restore_candrabindu(bare_deva, &heuristic_nominal_stem(&norm_deva));
        let slp = deva_to_slp(&stem_guess);
        vec![SurfaceCandidate {
            pos: "nominal",
            stem_deva: stem_guess,
            source_tier: 30,
            can_be_voc: false,
            only_voc: false,
            stem_slp: slp,
        }]
    }

    fn collect_corpus_support(&mut self, items: &[(NormalizedPada, usize)]) {
        for (npada, freq) in items {
            let parts: Vec<&str> = npada.hyph_bare.split('-').collect();
            if parts.len() >= 2 && is_sup_compound_end(parts[parts.len() - 1]) {
                for sc in self.sup_padanta_to_stems(parts[parts.len() - 2]) {
                    if !sc.only_voc {
                        *self.stem_support.entry(sc.stem_deva).or_insert(0) += *freq;
                    }
                }
                continue;
            }
            let target = parts[parts.len() - 1];
            let allow_tin = parts.len() == 1 || target != parts[0];
            let cands = self.candidates_for_word(target, allow_tin);
            let target_slp = deva_to_slp(&target.replace('ँ', "ं"));
            for sc in cands {
                if sc.pos == "nominal" || sc.pos == "avyaya" {
                    if !sc.only_voc && sc.source_tier >= 75 {
                        if sc.stem_slp != target_slp || sc.pos == "avyaya" {
                            *self.stem_support.entry(sc.stem_deva).or_insert(0) += *freq;
                        } else {
                            *self.stem_support.entry(sc.stem_deva).or_insert(0) += (*freq).min(1);
                        }
                    }
                } else if sc.pos == "tinanta" {
                    *self.dhatu_support.entry(sc.stem_deva).or_insert(0) += *freq;
                }
            }
        }
    }

    fn pick_best_candidate(
        &self,
        norm_bare: &str,
        cands: &[SurfaceCandidate],
        vw: Option<&VedawebEntry>,
        is_compound_tail: bool,
    ) -> SurfaceCandidate {
        let norm_slp = deva_to_slp(norm_bare);
        let score = |c: &SurfaceCandidate| -> f64 {
            let mut s = c.source_tier as f64;
            if c.pos == "nominal" || c.pos == "avyaya" {
                let sup = *self.stem_support.get(&c.stem_deva).unwrap_or(&0);
                s += ((sup as f64).ln_1p() * 2.0).min(10.0);
                if c.stem_slp == norm_slp && c.pos == "nominal" && sup <= 2 {
                    s -= 26.0;
                }
                if c.only_voc {
                    s -= 8.0;
                }
            } else {
                let dsup = *self.dhatu_support.get(&c.stem_deva).unwrap_or(&0);
                s += ((dsup as f64).ln_1p() * 1.5).min(10.0);
                if is_compound_tail {
                    s -= 20.0;
                }
            }
            if let Some(vw) = vw {
                if vw.pos == "root_verb" {
                    if c.pos == "tinanta" {
                        s += 45.0;
                        if vw.stems.iter().any(|r| r == &c.stem_deva) {
                            s += 15.0;
                        }
                    } else {
                        s -= 35.0;
                    }
                } else if matches!(vw.pos.as_str(), "nominal" | "pronoun" | "root_participle") {
                    if c.pos == "nominal" {
                        s += 30.0;
                    } else if c.pos == "tinanta" {
                        s -= 30.0;
                    }
                } else if vw.pos == "invariable" {
                    if c.pos == "avyaya" {
                        s += 35.0;
                    } else if c.pos == "tinanta" {
                        s -= 35.0;
                    }
                }
            }
            s
        };

        let best = cands
            .iter()
            .max_by(|a, b| {
                score(a)
                    .partial_cmp(&score(b))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .cloned()
            .unwrap();
        if let Some(vw) = vw {
            if vw.pos == "root_verb"
                && best.pos != "tinanta"
                && !vw.stems.is_empty()
                && !is_compound_tail
            {
                let rt = vw.stems[0].clone();
                let slp = deva_to_slp(&rt);
                return SurfaceCandidate {
                    pos: "tinanta",
                    stem_deva: rt,
                    source_tier: 85,
                    can_be_voc: false,
                    only_voc: false,
                    stem_slp: slp,
                };
            }
        }
        best
    }

    fn resolve_word(&mut self, npada: &NormalizedPada) -> (&'static str, String, bool, bool) {
        let parts: Vec<&str> = npada.hyph_bare.split('-').collect();
        let norm_full = npada.clean_bare.replace('ँ', "ं");
        let vw_full = self.vedaweb.get(&norm_full).cloned();

        if parts.len() >= 2 && is_sup_compound_end(parts[parts.len() - 1]) {
            let stem_last = self.sup_padanta_to_stems(parts[parts.len() - 2])[0]
                .stem_deva
                .clone();
            let prefix = parts[..parts.len() - 2].join("-");
            let stem_hyph = if prefix.is_empty() {
                stem_last
            } else {
                format!("{prefix}-{stem_last}")
            };
            return ("nominal", stem_hyph, false, false);
        }

        if parts.len() >= 2 {
            let last = parts[parts.len() - 1];
            let norm_last = last.replace('ँ', "ं");
            let vw = vw_full.or_else(|| self.vedaweb.get(&norm_last).cloned());
            let allow_tin = known_avyayas().contains(parts[0]);
            let cands = self.candidates_for_word(last, allow_tin);
            let chosen = self.pick_best_candidate(&norm_last, &cands, vw.as_ref(), true);
            if chosen.pos == "tinanta" {
                return ("tinanta", chosen.stem_deva, false, false);
            }
            let prefix = parts[..parts.len() - 1].join("-");
            return (
                chosen.pos,
                format!("{prefix}-{}", chosen.stem_deva),
                chosen.can_be_voc,
                chosen.only_voc,
            );
        }

        let cands = self.candidates_for_word(&npada.clean_bare, true);
        let chosen = self.pick_best_candidate(&norm_full, &cands, vw_full.as_ref(), false);
        (chosen.pos, chosen.stem_deva, chosen.can_be_voc, chosen.only_voc)
    }
}

fn project_form_to_stem_marks(
    form_hyph: &str,
    form_marks: &[String],
    stem_hyph: &str,
    had_sup_suffix: bool,
) -> Vec<String> {
    let stem_clean = stem_hyph.replace('-', "");
    let stem_syls = fast_scan_deva_syllables(&stem_clean);
    let n_stem = stem_syls.len();
    if n_stem == 0 {
        return Vec::new();
    }
    if form_marks.is_empty() || form_marks.iter().all(|m| m.is_empty()) {
        return vec![String::new(); n_stem];
    }
    let f_parts: Vec<&str> = form_hyph.split('-').collect();
    let s_parts: Vec<&str> = stem_hyph.split('-').collect();
    if had_sup_suffix && f_parts.len() >= 2 {
        let sup_len = fast_scan_deva_syllables(f_parts[f_parts.len() - 1]).len();
        let stem_side_hyph = f_parts[..f_parts.len() - 1].join("-");
        let n_stem_side = form_marks.len().saturating_sub(sup_len);
        let mut remapped = form_marks[..n_stem_side].to_vec();
        if form_marks[n_stem_side..].iter().any(|m| !m.is_empty())
            && remapped.iter().all(|m| m.is_empty())
        {
            if let Some(last) = remapped.last_mut() {
                *last = "U".to_string();
            }
        }
        return project_form_to_stem_marks(&stem_side_hyph, &remapped, stem_hyph, false);
    }

    if s_parts.len() >= 2 && f_parts.len() == s_parts.len() {
        let mut out = Vec::new();
        let mut f_off = 0usize;
        for idx in 0..s_parts.len() {
            let fn_cnt = fast_scan_deva_syllables(f_parts[idx]).len();
            let end = (f_off + fn_cnt).min(form_marks.len());
            let sub_f = &form_marks[f_off..end];
            f_off = end;
            if idx + 1 < s_parts.len() {
                let sn = fast_scan_deva_syllables(s_parts[idx]).len();
                let mut sub_proj: Vec<String> = sub_f.iter().take(sn).cloned().collect();
                while sub_proj.len() < sn {
                    sub_proj.push(String::new());
                }
                out.extend(sub_proj);
            } else {
                out.extend(project_form_to_stem_marks(
                    f_parts[idx],
                    sub_f,
                    s_parts[idx],
                    false,
                ));
            }
        }
        return out;
    }

    let form_clean = form_hyph.replace('-', "");
    let form_syls = fast_scan_deva_syllables(&form_clean);
    let form_chars: Vec<char> = form_clean.chars().collect();
    let stem_chars: Vec<char> = stem_clean.chars().collect();
    let has_jatya_glide = |chars: &[char], syl_start: usize| -> bool {
        let c = chars.get(syl_start).copied();
        let prev = syl_start.checked_sub(1).and_then(|k| chars.get(k).copied());
        matches!(c, Some('य' | 'व')) && prev == Some('्')
    };
    let n_form = form_syls.len();
    let mut out_marks = vec![String::new(); n_stem];

    for (acc_idx, mk) in form_marks.iter().enumerate() {
        if mk.is_empty() {
            continue;
        }
        let has_glide_form = form_syls
            .get(acc_idx)
            .is_some_and(|&(s, _, _)| has_jatya_glide(&form_chars, s));
        let has_glide_stem = stem_syls
            .get(acc_idx)
            .is_some_and(|&(s, _, _)| has_jatya_glide(&stem_chars, s));
        let is_final_glide = acc_idx + 1 == n_form
            && n_form >= 2
            && (has_glide_form
                || stem_clean.ends_with(['इ', 'ई', 'उ', 'ऊ', 'ऋ', 'ि', 'ी', 'ु', 'ू', 'ृ']))
            && (stem_clean.ends_with(['ि', 'ी', 'ु', 'ू', 'ृ', 'इ', 'ई', 'उ', 'ऊ', 'ऋ'])
                || n_form < n_stem);
        if acc_idx >= n_stem || (is_final_glide && n_form < n_stem) {
            out_marks[n_stem - 1] = "U".to_string();
        } else if acc_idx + 1 == n_stem && mk == "S" && !has_glide_stem {
            out_marks[acc_idx] = "U".to_string();
        } else if mk == "S" && !has_glide_stem {
            out_marks[acc_idx] = "U".to_string();
        } else {
            out_marks[acc_idx] = mk.clone();
        }
    }
    out_marks
}

fn build_stem_headwords(bare_stem: &str, extras: Option<&BTreeSet<String>>) -> Vec<String> {
    let mut raw: Vec<String> = Vec::new();
    let no_hyph = bare_stem.replace('-', "");
    if !no_hyph.is_empty() {
        raw.push(no_hyph);
    }
    if bare_stem.contains('-') {
        let joined = join_compound_sandhi(bare_stem);
        if !joined.is_empty() && !raw.contains(&joined) {
            raw.push(joined);
        }
    }
    if !bare_stem.is_empty() && !raw.contains(&bare_stem.to_string()) {
        raw.push(bare_stem.to_string());
    }
    if let Some(ex) = extras {
        for e in ex {
            if !e.is_empty() && !raw.contains(e) {
                raw.push(e.clone());
            }
        }
    }
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for hw in raw {
        if seen.insert(hw.clone()) {
            out.push(hw.clone());
        }
        if hw.contains('ँ') {
            let alt = hw.replace('ँ', "ं");
            if seen.insert(alt.clone()) {
                out.push(alt);
            }
        }
    }
    out
}

fn format_citations(loci: &[String], max_citations: usize) -> String {
    let mut uniq = Vec::new();
    let mut seen = HashSet::new();
    for l in loci {
        if !l.is_empty() && seen.insert(l.clone()) {
            uniq.push(l.clone());
        }
    }
    if uniq.is_empty() {
        return String::new();
    }
    if uniq.len() > max_citations {
        format!(
            "{}, … (+{})",
            uniq[..max_citations].join(", "),
            uniq.len() - max_citations
        )
    } else {
        uniq.join(", ")
    }
}

/// Build `kyv-tb-prakRti-svara` in pure Rust from `kyv-tb-pada-svara.babylon`.
pub fn build_tb_prakrti_svara(
    padasvara_dir: &Path,
    dest_dir: &Path,
    vedaweb_dir: &Path,
) -> Result<(usize, usize, usize), String> {
    build_taittiriya_prakrti_svara("tb", padasvara_dir, dest_dir, vedaweb_dir)
}

pub fn build_taittiriya_prakrti_svara(
    corpus: &str,
    padasvara_dir: &Path,
    dest_dir: &Path,
    vedaweb_dir: &Path,
) -> Result<(usize, usize, usize), String> {
    assert_writable_dict_dest(dest_dir)?;
    let cp = corpus.to_ascii_lowercase();
    let (src_name, dest_name, title_desc) = match cp.as_str() {
        "tk" => (
            "kyv-tk-pada-svara",
            "kyv-tk-prakRti-svara",
            "Kṛṣṇa Yajurveda Taittirīya Kāṭhaka prakṛti-svara",
        ),
        "ms" => (
            "kyv-ms-pada-svara",
            "kyv-ms-prakRti-svara",
            "Kṛṣṇa Yajurveda Maitrāyaṇī Saṃhitā prakṛti-svara",
        ),
        "ks" => (
            "kyv-ks-pada-svara",
            "kyv-ks-prakRti-svara",
            "Kṛṣṇa Yajurveda Kāṭhaka Saṃhitā prakṛti-svara",
        ),
        "sb-m" => (
            "syv-sb-m-pada-svara",
            "syv-sb-m-prakRti-svara",
            "Śukla Yajurveda Mādhyandina Śatapatha Brāhmaṇa prakṛti-svara",
        ),
        "sb-k" => (
            "syv-sb-k-pada-svara",
            "syv-sb-k-prakRti-svara",
            "Śukla Yajurveda Kāṇva Śatapatha Brāhmaṇa prakṛti-svara",
        ),
        _ => (
            "kyv-tb-pada-svara",
            "kyv-tb-prakRti-svara",
            "Kṛṣṇa Yajurveda Taittirīya Brāhmaṇa prakṛti-svara",
        ),
    };
    let src_bab = padasvara_dir.join(format!("{src_name}.babylon"));
    let src_txt = fs::read_to_string(&src_bab).map_err(|e| format!("read {}: {e}", src_bab.display()))?;

    let existing_prak = dest_dir.join(format!("{dest_name}.babylon"));
    let (existing_stem_briefs, _) = load_existing_babylon_metadata(&existing_prak);
    let (pada_briefs, pada_derivs) = load_existing_babylon_metadata(&src_bab);

    // Parse `(raw_form, freq, loci)` from `kyv-tb-pada-svara.babylon`
    let mut normalized: Vec<(NormalizedPada, usize, Vec<String>, String)> = Vec::new();
    for blk in src_txt.split("\n\n") {
        let lines: Vec<&str> = blk.lines().collect();
        if lines.len() < 2 || lines[0].starts_with('#') {
            continue;
        }
        let body = lines[1..].join("<br>");
        let parts: Vec<&str> = body
            .split("<br>")
            .map(|p| p.trim())
            .filter(|p| !p.starts_with(DERIVATION_PREFIX) && !p.is_empty())
            .collect();
        if parts.is_empty() {
            continue;
        }
        let Some(cap) = re_entry_head().captures(parts[0]) else {
            continue;
        };
        let raw_form = cap[1].trim().to_string();
        let freq: usize = cap[2].parse().unwrap_or(1);
        let loci_part = if parts.len() >= 2 && looks_like_loci_part(parts[parts.len() - 1]) {
            parts[parts.len() - 1]
        } else {
            ""
        };
        let loci: Vec<String> = loci_part
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && !s.starts_with('…'))
            .collect();
        if let Some(np) = normalize_us_pada(&raw_form) {
            normalized.push((strip_enclitic_iva(np), freq, loci, raw_form));
        }
    }

    let vedaweb_prior = load_vedaweb_prior(vedaweb_dir);
    let mut resolver = MorphResolver::new(vedaweb_prior);
    let support_in: Vec<(NormalizedPada, usize)> =
        normalized.iter().map(|(n, f, _, _)| (n.clone(), *f)).collect();
    resolver.collect_corpus_support(&support_in);

    #[derive(Default)]
    struct StemVariantObs {
        nonvoc_freq: usize,
        ambig_voc_freq: usize,
        onlyvoc_freq: usize,
        loci_nonvoc: Vec<String>,
        loci_voc: Vec<String>,
    }

    let mut nom_obs: HashMap<String, HashMap<String, StemVariantObs>> = HashMap::new();
    let mut nom_derivs: HashMap<(String, String), HashMap<String, usize>> = HashMap::new();
    let mut nom_brief_fb: HashMap<String, String> = HashMap::new();
    let mut nom_unacc_only: HashMap<String, HashMap<String, usize>> = HashMap::new();
    let mut nom_unacc_loci: HashMap<String, Vec<String>> = HashMap::new();
    let mut nom_unacc_derivs: HashMap<String, HashMap<String, usize>> = HashMap::new();
    let mut nom_extras: HashMap<String, BTreeSet<String>> = HashMap::new();

    let mut dhatu_forms: HashMap<String, HashMap<String, usize>> = HashMap::new();
    let mut dhatu_unacc_forms: HashMap<String, HashMap<String, usize>> = HashMap::new();
    let mut dhatu_loci: HashMap<String, Vec<String>> = HashMap::new();
    let mut dhatu_derivs: HashMap<String, HashMap<String, usize>> = HashMap::new();
    let mut dhatu_brief_fb: HashMap<String, String> = HashMap::new();

    for (npada, freq, loci, raw_form) in &normalized {
        let (pos, stem_hyph, mut can_be_voc, mut only_voc) = resolver.resolve_word(npada);
        let f_derivs: Vec<String> = pada_derivs
            .get(&npada.us_form)
            .or_else(|| pada_derivs.get(raw_form))
            .or_else(|| pada_derivs.get(&npada.us_form.replace('ँ', "ं")))
            .cloned()
            .unwrap_or_default();
        let f_brief = pada_briefs
            .get(&npada.us_form)
            .or_else(|| pada_briefs.get(raw_form))
            .cloned();

        if pos == "tinanta" {
            let bucket = if npada.is_unaccented {
                &mut dhatu_unacc_forms
            } else {
                &mut dhatu_forms
            };
            *bucket
                .entry(stem_hyph.clone())
                .or_default()
                .entry(npada.us_form.clone())
                .or_insert(0) += *freq;
            dhatu_loci
                .entry(stem_hyph.clone())
                .or_default()
                .extend(loci.iter().cloned());
            for d in &f_derivs {
                *dhatu_derivs
                    .entry(stem_hyph.clone())
                    .or_default()
                    .entry(d.clone())
                    .or_insert(0) += *freq;
            }
            if let Some(b) = f_brief {
                dhatu_brief_fb.entry(stem_hyph).or_insert(b);
            }
            continue;
        }

        let parts: Vec<&str> = npada.hyph_bare.split('-').collect();
        let had_sup = parts.len() >= 2 && is_sup_compound_end(parts[parts.len() - 1]);
        let stem_bare_nohyph = stem_hyph.replace('-', "");
        let stem_group_key = stem_bare_nohyph.replace('ँ', "ं");
        if had_sup {
            nom_extras
                .entry(stem_group_key.clone())
                .or_default()
                .insert(stem_bare_nohyph.clone());
        }
        if let Some(b) = f_brief {
            nom_brief_fb.entry(stem_group_key.clone()).or_insert(b);
        }

        let stem_marks =
            project_form_to_stem_marks(&npada.hyph_bare, &npada.marks, &stem_hyph, had_sup);
        let sasvara_stem = apply_us_marks_to_hyph(&stem_hyph, &stem_marks);

        if npada.is_unaccented || (npada.marks.iter().all(|m| m.is_empty()) && pos != "avyaya") {
            *nom_unacc_only
                .entry(stem_group_key.clone())
                .or_default()
                .entry(stem_hyph.clone())
                .or_insert(0) += *freq;
            nom_unacc_loci
                .entry(stem_group_key.clone())
                .or_default()
                .extend(loci.iter().cloned());
            for d in &f_derivs {
                *nom_unacc_derivs
                    .entry(stem_group_key.clone())
                    .or_default()
                    .entry(d.clone())
                    .or_insert(0) += *freq;
            }
            continue;
        }

        if pos == "avyaya" {
            can_be_voc = false;
            only_voc = false;
        }

        let slot = nom_obs
            .entry(stem_group_key.clone())
            .or_default()
            .entry(sasvara_stem.clone())
            .or_default();
        for d in &f_derivs {
            *nom_derivs
                .entry((stem_group_key.clone(), sasvara_stem.clone()))
                .or_default()
                .entry(d.clone())
                .or_insert(0) += *freq;
        }
        if only_voc {
            slot.onlyvoc_freq += *freq;
            slot.loci_voc.extend(loci.iter().cloned());
        } else if can_be_voc {
            slot.ambig_voc_freq += *freq;
            slot.loci_nonvoc.extend(loci.iter().cloned());
        } else {
            slot.nonvoc_freq += *freq;
            slot.loci_nonvoc.extend(loci.iter().cloned());
        }
    }

    let mut defs: Vec<(Vec<String>, String)> = Vec::new();
    let mut emitted_nominals = 0usize;
    let mut emitted_dhatus = 0usize;

    let mut all_stem_keys: BTreeSet<String> = nom_obs.keys().cloned().collect();
    all_stem_keys.extend(nom_unacc_only.keys().cloned());

    for key in all_stem_keys {
        let mut emitted: Vec<(String, usize, &'static str, String)> = Vec::new();
        if let Some(vmap) = nom_obs.get(&key) {
            let has_pure_nonvoc = vmap.values().any(|v| v.nonvoc_freq > 0);
            let has_any_non_onlyvoc = vmap.values().any(|v| v.nonvoc_freq + v.ambig_voc_freq > 0);
            if has_any_non_onlyvoc {
                let max_nonvoc = vmap.values().map(|v| v.nonvoc_freq).max().unwrap_or(0);
                let unacc_encl_freq = if enclitic_particles().contains(key.as_str()) {
                    vmap.get(&key).map(|v| v.nonvoc_freq).unwrap_or(0)
                        + nom_unacc_only
                            .get(&key)
                            .map(|m| m.values().sum::<usize>())
                            .unwrap_or(0)
                } else {
                    0
                };
                let non0_nonvoc_exists = vmap.iter().any(|(st, v)| {
                    v.nonvoc_freq > 0
                        && fast_scan_deva_syllables(&st.replace('-', ""))
                            .iter()
                            .enumerate()
                            .any(|(i, (_, _, mks))| {
                                i > 0 && (mks.contains(US_UDATTA) || mks.contains(US_SVARITA))
                            })
                });
                for (sas_stem, obs) in vmap {
                    if has_pure_nonvoc
                        && obs.nonvoc_freq == 0
                        && obs.ambig_voc_freq > 0
                        && max_nonvoc >= 2 * obs.ambig_voc_freq
                    {
                        let syls = fast_scan_deva_syllables(&sas_stem.replace('-', ""));
                        if syls.len() >= 2
                            && (syls[0].2.contains(US_UDATTA) || syls[0].2.contains(US_SVARITA))
                            && non0_nonvoc_exists
                        {
                            continue;
                        }
                    }
                    let tot = obs.nonvoc_freq + obs.ambig_voc_freq;
                    if enclitic_particles().contains(key.as_str())
                        && (sas_stem.contains(US_UDATTA) || sas_stem.contains(US_SVARITA))
                        && unacc_encl_freq >= 5 * tot.max(1)
                    {
                        continue;
                    }
                    if tot > 0 {
                        emitted.push((
                            sas_stem.clone(),
                            tot,
                            "",
                            format_citations(&obs.loci_nonvoc, 40),
                        ));
                    }
                }
            }
            if emitted.is_empty() {
                for (sas_stem, obs) in vmap {
                    if obs.onlyvoc_freq > 0 {
                        emitted.push((
                            sas_stem.clone(),
                            obs.onlyvoc_freq,
                            " [सम्बोधनमात्रम्]",
                            format_citations(&obs.loci_voc, 40),
                        ));
                    }
                }
            }
        } else if let Some(umap) = nom_unacc_only.get(&key) {
            if let Some((best_u, &u_freq)) = umap
                .iter()
                .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)))
            {
                let locs = nom_unacc_loci.get(&key).map(|v| v.as_slice()).unwrap_or(&[]);
                emitted.push((
                    best_u.clone(),
                    u_freq,
                    " [अनुदात्त/अस्वरित]",
                    format_citations(locs, 40),
                ));
            }
        }
        if emitted.is_empty() {
            continue;
        }
        emitted.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let canonical_bare = strip_all_accents(&emitted[0].0);
        let hws = build_stem_headwords(&canonical_bare, nom_extras.get(&key));

        for (sas_stem, freq, tag, loci_str) in emitted {
            let bare = strip_all_accents(&sas_stem).replace('ँ', "ं");
            let bare_nodash = bare.replace('-', "");
            let brief = existing_stem_briefs
                .get(&sas_stem)
                .or_else(|| existing_stem_briefs.get(&bare))
                .or_else(|| existing_stem_briefs.get(&bare_nodash))
                .or_else(|| nom_brief_fb.get(&key))
                .cloned()
                .unwrap_or_default();
            let d_ctr = nom_derivs.get(&(key.clone(), sas_stem.clone())).or_else(|| {
                if tag.contains("अनुदात्त/अस्वरित") {
                    nom_unacc_derivs.get(&key)
                } else {
                    None
                }
            });
            let deriv_line = if let Some(dc) = d_ctr {
                let mut dv: Vec<(&String, &usize)> = dc.iter().collect();
                dv.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
                let joined = dv
                    .into_iter()
                    .map(|(d, _)| d.as_str())
                    .collect::<Vec<_>>()
                    .join(" · ");
                if joined.is_empty() {
                    String::new()
                } else {
                    format!("{DERIVATION_PREFIX}{joined}")
                }
            } else {
                String::new()
            };
            let mut body_parts = vec![format!("{sas_stem}{tag} ({freq})")];
            if !brief.is_empty() {
                body_parts.push(brief);
            }
            if !deriv_line.is_empty() {
                body_parts.push(deriv_line);
            }
            if !loci_str.is_empty() {
                body_parts.push(loci_str);
            }
            defs.push((hws.clone(), body_parts.join("<br>")));
            emitted_nominals += 1;
        }
    }

    let mut all_dhatus: BTreeSet<String> = dhatu_forms.keys().cloned().collect();
    all_dhatus.extend(dhatu_unacc_forms.keys().cloned());
    for dhatu in all_dhatus {
        let mut merged: HashMap<String, usize> = HashMap::new();
        if let Some(m) = dhatu_forms.get(&dhatu) {
            for (k, &v) in m {
                *merged.entry(k.clone()).or_insert(0) += v;
            }
        }
        if let Some(m) = dhatu_unacc_forms.get(&dhatu) {
            for (k, &v) in m {
                *merged.entry(k.clone()).or_insert(0) += v;
            }
        }
        let mut combined: Vec<(String, usize)> = merged.into_iter().collect();
        combined.sort_by(|a, b| {
            let a_acc = if a.0.contains(US_UDATTA) || a.0.contains(US_SVARITA) {
                0
            } else {
                1
            };
            let b_acc = if b.0.contains(US_UDATTA) || b.0.contains(US_SVARITA) {
                0
            } else {
                1
            };
            a_acc
                .cmp(&b_acc)
                .then_with(|| b.1.cmp(&a.1))
                .then_with(|| a.0.cmp(&b.0))
        });
        let total_freq: usize = combined.iter().map(|(_, c)| *c).sum();
        let forms_str = combined
            .iter()
            .map(|(f, c)| format!("{f} ({c})"))
            .collect::<Vec<_>>()
            .join(" · ");
        let loci_str = dhatu_loci
            .get(&dhatu)
            .map(|v| format_citations(v, 40))
            .unwrap_or_default();
        let dh_brief = existing_stem_briefs
            .get(&dhatu)
            .or_else(|| existing_stem_briefs.get(&dhatu.replace('ँ', "ं")))
            .or_else(|| dhatu_brief_fb.get(&dhatu))
            .cloned()
            .unwrap_or_default();
        let dh_deriv_line = if let Some(dc) = dhatu_derivs.get(&dhatu) {
            let mut dv: Vec<(&String, &usize)> = dc.iter().collect();
            dv.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
            let joined = dv
                .into_iter()
                .map(|(d, _)| d.as_str())
                .collect::<Vec<_>>()
                .join(" · ");
            if joined.is_empty() {
                String::new()
            } else {
                format!("{DERIVATION_PREFIX}{joined}")
            }
        } else {
            String::new()
        };
        let mut body_parts = vec![format!("{dhatu} [धातुः] ({total_freq})")];
        if !dh_brief.is_empty() {
            body_parts.push(dh_brief);
        }
        body_parts.push(forms_str);
        if !dh_deriv_line.is_empty() {
            body_parts.push(dh_deriv_line);
        }
        if !loci_str.is_empty() {
            body_parts.push(loci_str);
        }
        let hws = build_stem_headwords(&dhatu, None);
        defs.push((hws, body_parts.join("<br>")));
        emitted_dhatus += 1;
    }

    write_babylon_file(dest_dir, dest_name, &defs)?;
    let readme = format!(
        "## {dest_name}\n\
- {title_desc} (stems & dhātus, US notation).\n\
- Built by pure-Rust `doc-curation accent rebuild-tb-dicts` from `{src_name}`.\n"
    );
    let _ = fs::write(dest_dir.join("README.md"), readme);

    Ok((defs.len(), emitted_nominals, emitted_dhatus))
}

pub fn rebuild_taittiriya_dicts(
    corpus: &str,
    source_dir: Option<&Path>,
    padasvara_dest: Option<&Path>,
    prakrti_dest: Option<&Path>,
) -> Result<TbDictBuildStats, String> {
    let cp = corpus.to_ascii_lowercase();
    let (def_src, def_ps, def_pr) = match cp.as_str() {
        "tk" => (TK_SOURCE_DIR, TK_PADASVARA_DEST, TK_PRAKRTI_DEST),
        "ms" => (MS_SOURCE_DIR, MS_PADASVARA_DEST, MS_PRAKRTI_DEST),
        "ks" => (KS_SOURCE_DIR, KS_PADASVARA_DEST, KS_PRAKRTI_DEST),
        "sb-m" => (SBM_SOURCE_DIR, SBM_PADASVARA_DEST, SBM_PRAKRTI_DEST),
        "sb-k" => (SBK_SOURCE_DIR, SBK_PADASVARA_DEST, SBK_PRAKRTI_DEST),
        _ => (TB_SOURCE_DIR, TB_PADASVARA_DEST, TB_PRAKRTI_DEST),
    };
    let src = source_dir.unwrap_or_else(|| Path::new(def_src));
    let ps_dest = padasvara_dest.unwrap_or_else(|| Path::new(def_ps));
    let pr_dest = prakrti_dest.unwrap_or_else(|| Path::new(def_pr));
    let (ps_entries, ps_tokens, ps_skipped) =
        build_taittiriya_padasvara(corpus, src, ps_dest, Path::new(VISHVASA_ROOT))?;
    let (pr_entries, pr_noms, pr_dhatus) =
        build_taittiriya_prakrti_svara(corpus, ps_dest, pr_dest, Path::new(VEDAWEB_RK_DIR))?;
    Ok(TbDictBuildStats {
        padasvara_entries: ps_entries,
        padasvara_tokens: ps_tokens,
        padasvara_skipped: ps_skipped,
        prakrti_entries: pr_entries,
        prakrti_nominals: pr_noms,
        prakrti_dhatus: pr_dhatus,
    })
}

pub fn rebuild_tb_dicts(
    source_dir: Option<&Path>,
    padasvara_dest: Option<&Path>,
    prakrti_dest: Option<&Path>,
) -> Result<TbDictBuildStats, String> {
    rebuild_taittiriya_dicts("tb", source_dir, padasvara_dest, prakrti_dest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tb_locus_and_sandhi_headwords() {
        assert_eq!(
            locus_for_tb_file(Path::new("2/4_upahomAdi/2_20-24_A_tvA_hArSham.md")),
            Some((vec![2, 4, 2], "2.4.2".to_string()))
        );
        assert_eq!(
            locus_for_ms_file(Path::new("1/06/12.md")),
            Some((vec![1, 6, 12], "1.6.12".to_string()))
        );
        assert_eq!(
            locus_for_ks_file(Path::new("3_orimikA/40_hiraNyagarbham/14.md")),
            Some((vec![3, 40, 14], "40.14".to_string()))
        );
        assert_eq!(
            locus_for_ks_file(Path::new("5_ashvamedhaH/13_shAdAnuvachanam/10.md")),
            Some((vec![5, 13, 10], "5.13.10".to_string()))
        );
        assert_eq!(
            locus_for_sb_file(Path::new("01/06/4.md")),
            Some((vec![1, 6, 4], "1.6.4".to_string()))
        );
        assert_eq!(
            locus_for_sb_file(Path::new("14/01-05_bRhad-AraNyakopaniShat/01-02_madhu-kANDaH/01/1.md")),
            Some((vec![14, 1, 1], "14.1.1".to_string()))
        );
        assert_eq!(
            locus_for_sb_file(Path::new("03_uddhArikANDam/02/5.md")),
            Some((vec![3, 2, 5], "3.2.5".to_string()))
        );
        let k_idx = build_kandika_index("## ०१\nfoo\n## ०९\nbar\n");
        assert_eq!(kandika_locus_at("1.6.4", &k_idx, 10), "1.6.4.1");
        assert_eq!(kandika_locus_at("1.6.4", &k_idx, 25), "1.6.4.9");
        assert_eq!(join_compound_sandhi("अंहः-मुच्"), "अंहोमुच्");
        assert_eq!(join_compound_sandhi("वृत्र-हा"), "वृत्रहा");
        assert_eq!(
            build_visvara_headwords("अंशः"),
            vec!["अंशः".to_string(), "अंश".to_string()]
        );
        assert!(!looks_like_loci_part("hither (Griffith 2.8.7), lat (Gemini 3.8 2.1.4)"));
        assert!(looks_like_loci_part("1.1.4, 2.4.2, … (+5)"));
    }

    #[test]
    fn test_kosha_loads_when_present() {
        let p = Path::new(super::super::kosha::DEFAULT_VIDYUT_KOSHA);
        if p.is_dir() {
            let k = vidyut_kosha::Kosha::new(p).expect("vidyut-latest/kosha must decode cleanly");
            assert!(!k.get_all("aMSas").is_empty());
        }
    }

    #[test]
    fn test_extract_padas_from_block() {
        let (ps, sk) = extract_padas_from_block(
            "अभि᳓ । तिष्ठ । पृतन्यतः᳓ । इ᳓न्द्रः । इव । वृत्र-हा᳓ ।",
        );
        assert_eq!(sk, 0);
        assert_eq!(ps.len(), 6);
        assert_eq!(ps[2], "पृतन्यतः᳓");
        assert_eq!(ps[5], "वृत्र-हा᳓");
    }
}
