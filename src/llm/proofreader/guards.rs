use fancy_regex::Regex as FRegex;
use regex::Regex;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use md_curation::content_processor::details::common::{self as md_details, DetailBlock};

fn re_f(pattern: &str) -> FRegex {
    FRegex::new(pattern).unwrap()
}
fn re_r(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap()
}

fn sug_or_tag_re() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| re_f(r"(?s)\[\[[^\]]+\]\]|<<MULAM_\d{4}>>|<!--.*?-->|<[^>]+>"))
}
fn code_fence_wrap_re() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| re_f(r"(?s)^\s*```(?:markdown|md)?\s*\n(.*?)\n?\s*```\s*$"))
}
fn think_block_re() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| re_f(r"(?s)^\s*<think>.*?</think>\s*"))
}

static INDEP_VOWEL_TO_MATRA: &[(&str, &str)] = &[
    ("आ", "ा"), ("इ", "ि"), ("ई", "ी"), ("उ", "ु"), ("ऊ", "ू"),
    ("ऋ", "ृ"), ("ॠ", "ॄ"), ("ए", "े"), ("ऐ", "ै"), ("ओ", "ो"), ("औ", "ौ"),
];

fn halant_vowel_re() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| re_f(r"([\u0915-\u0939])\u094d[\s\-\u2013\u2014]+([\u0905-\u0914])"))
}

fn vowel_sandhi_merger(left: &str, right: &str) -> Option<&'static str> {
    match (left, right) {
        ("", "अ") => Some("ा"), ("", "आ") => Some("ा"), ("ा", "अ") => Some("ा"), ("ा", "आ") => Some("ा"),
        ("", "इ") => Some("े"), ("", "ई") => Some("े"), ("ा", "इ") => Some("े"), ("ा", "ई") => Some("े"),
        ("", "उ") => Some("ो"), ("", "ऊ") => Some("ो"), ("ा", "उ") => Some("ो"), ("ा", "ऊ") => Some("ो"),
        ("", "ऋ") => Some("र्"), ("ा", "ऋ") => Some("र्"),
        ("", "ए") => Some("ै"), ("", "ऐ") => Some("ै"), ("ा", "ए") => Some("ै"), ("ा", "ऐ") => Some("ै"),
        ("", "ओ") => Some("ौ"), ("", "औ") => Some("ौ"), ("ा", "ओ") => Some("ौ"), ("ा", "औ") => Some("ौ"),
        ("ि", "इ") => Some("ी"), ("ि", "ई") => Some("ी"), ("ी", "इ") => Some("ी"), ("ी", "ई") => Some("ी"),
        ("ु", "उ") => Some("ू"), ("ु", "ऊ") => Some("ू"), ("ू", "उ") => Some("ू"), ("ू", "ऊ") => Some("ू"),
        ("ृ", "ऋ") => Some("ॄ"), ("ृ", "ॠ") => Some("ॄ"),
        _ => None,
    }
}

fn yan_sandhi(matra: &str) -> Option<&'static str> {
    match matra {
        "ि" | "ी" => Some("्य्"),
        "ु" | "ू" => Some("्व्"),
        "ृ" => Some("्र्"),
        _ => None,
    }
}

fn dev_word_chunk_re() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| re_f(r"\[\[([^|\]]+)\|([^\]]+)\]\]|\[\[\?\?\]\]|\[\[P\d+[a-zA-Z]?\]\]|<<MULAM_\d{4}>>|<!--.*?-->|[\u0900-\u0963\u0971-\u097f\u1cd0-\u1cff]+(?:[-–—]+[\u0900-\u0963\u0971-\u097f\u1cd0-\u1cff]+)*"))
}

pub fn strip_llm_wrappers(text: &str) -> String {
    if text.is_empty() { return String::new(); }
    let cleaned = think_block_re().replace(text, "");
    if let Ok(Some(m)) = code_fence_wrap_re().captures(&cleaned) {
        return m.get(1).map(|g| g.as_str().to_string()).unwrap_or_else(|| cleaned.to_string());
    }
    cleaned.to_string()
}

fn frontmatter_block_re() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| re_f(r"(?s)\A(?:\+\+\+\n.*?\n\+\+\+|---\n.*?\n---)\n?"))
}
fn fenced_code_block_re() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| re_f(r"(?sm)^[ \t]*(`{3,}|~{3,})[^\n]*\n.*?\n[ \t]*\1[ \t]*(?:\n|$)"))
}
fn shortcode_or_comment_re() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| re_f(r"(?s)\{\{[<%].*?[>%]\}\}|<!--.*?-->"))
}

fn store_mask(masks: &mut Vec<(String, String)>, prefix: &str, raw: &str) -> String {
    let key = format!("<<{}_{}>>", prefix, format!("{:04}", masks.len()));
    masks.push((key.clone(), raw.to_string()));
    key
}

pub fn mask_protected_blocks(
    text: &str,
    protect_markdown_containers: bool,
    protect_mulam: bool,
) -> (String, Vec<(String, String)>) {
    let mut masks: Vec<(String, String)> = Vec::new();
    let mut work = text.to_string();

    if protect_markdown_containers && work.contains("js_include") {
        let spans = md_details::get_js_include_spans(&work);
        if !spans.is_empty() {
            // spans are char offsets
            let chars: Vec<char> = work.chars().collect();
            let mut parts: Vec<String> = Vec::new();
            let mut cursor = 0usize;
            for (s_start, s_end) in spans {
                let s_start = s_start.min(chars.len());
                let s_end = s_end.min(chars.len());
                if s_start < cursor { continue; }
                parts.push(chars[cursor..s_start].iter().collect());
                let raw: String = chars[s_start..s_end].iter().collect();
                parts.push(store_mask(&mut masks, "JSINC", &raw));
                cursor = s_end;
            }
            parts.push(chars[cursor..].iter().collect());
            work = parts.join("");
        }
    }

    if protect_mulam {
        let mut masks_ref = &mut masks;
        let replacer = |block: &DetailBlock| -> String {
            // We can't capture mut ref in dyn Fn easily; workaround below
            format!("<<MULAM_PLACEHOLDER_{}>>", block.start)
        };
        // Use replace_detail_blocks then do manual pass to preserve ordering like Python
        // Python: replace_detail_blocks with title_pattern r"(?s)(?:मूलम्|LLM proofreading state).*"
        // Easier: reimplement this specific pass manually.
        let blocks = md_details::parse_details(&work, Some(r"(?s)(?:मूलम्|LLM proofreading state).*"), false, false, false, false).unwrap_or_default();
        if !blocks.is_empty() {
            let chars: Vec<char> = work.chars().collect();
            let mut out = String::new();
            let mut pos = 0usize;
            for b in blocks {
                let s = b.start.min(chars.len());
                let e = b.end.min(chars.len());
                if s < pos { continue; }
                out.push_str(&chars[pos..s].iter().collect::<String>());
                out.push_str(&store_mask(&mut masks, "MULAM", &b.raw));
                pos = e;
            }
            out.push_str(&chars[pos..].iter().collect::<String>());
            work = out;
        }
    }

    if protect_markdown_containers {
        for prefix in ["FM", "CODE", "TAG"] {
            let re = match prefix {
                "FM" => frontmatter_block_re(),
                "CODE" => fenced_code_block_re(),
                "TAG" => shortcode_or_comment_re(),
                _ => unreachable!(),
            };
            let mut out = String::new();
            let mut last = 0usize;
            // fancy-regex find_iter
            let mut it = re.find_iter(&work);
            while let Some(Ok(m)) = it.next() {
                out.push_str(&work[last..m.start()]);
                out.push_str(&store_mask(&mut masks, prefix, m.as_str()));
                last = m.end();
            }
            out.push_str(&work[last..]);
            work = out;
        }
    }

    (work, masks)
}

pub fn restore_protected_blocks(text: &str, masks: &[(String, String)]) -> String {
    let mut out = text.to_string();
    for (key, orig) in masks.iter().rev() {
        out = out.replace(key, orig);
    }
    out
}

fn indep_vowel_to_matra(ch: char) -> Option<char> {
    match ch {
        'आ' => Some('ा'), 'इ' => Some('ि'), 'ई' => Some('ी'), 'उ' => Some('ु'), 'ऊ' => Some('ू'),
        'ऋ' => Some('ृ'), 'ॠ' => Some('ॄ'), 'ए' => Some('े'), 'ऐ' => Some('ै'), 'ओ' => Some('ो'), 'औ' => Some('ौ'),
        _ => None,
    }
}

pub fn canonical_sandhi_skeleton(text: &str) -> String {
    let mut s = sanscript::accent::strip_accents(text);
    let mut prev: Option<String> = None;
    loop {
        if prev.as_deref() == Some(&s) { break; }
        prev = Some(s.clone());
        // Replace halant + spaces/hyphens + indep vowel with merged form
        let mut out = String::new();
        let chars: Vec<char> = s.chars().collect();
        let mut i = 0usize;
        while i < chars.len() {
            // pattern: ([क-ह]) ् [\s\-\u2013\u2014]+ ([अ-औ])
            if i + 2 < chars.len() && is_cons(chars[i]) && chars[i + 1] == '्' {
                // find following spaces/hyphens then indep vowel
                let mut j = i + 2;
                let mut saw_sep = false;
                while j < chars.len() && (chars[j].is_whitespace() || chars[j] == '-' || chars[j] == '\u{2013}' || chars[j] == '\u{2014}') {
                    saw_sep = true; j += 1;
                }
                if saw_sep && j < chars.len() && is_indep_vowel(chars[j]) {
                    let v = chars[j];
                    if v == 'अ' {
                        out.push(chars[i]);
                    } else if let Some(m) = indep_vowel_to_matra(v) {
                        out.push(chars[i]);
                        out.push(m);
                    } else {
                        out.push(chars[i]);
                        out.push(v);
                    }
                    i = j + 1;
                    continue;
                }
            }
            out.push(chars[i]);
            i += 1;
        }
        s = out;
    }
    // nasal normalization
    let s = re_r(r"[ङञणनम]\u094d").replace_all(&s, "ं").to_string();
    let s = s.replace('ँ', "ं");
    re_r(r"[\s\-\u2013\u2014]+").replace_all(&s, "").to_string()
}

fn is_cons(c: char) -> bool { ('\u{0915}'..='\u{0939}').contains(&c) }
fn is_indep_vowel(c: char) -> bool { matches!(c, 'अ'..='औ') }
fn is_matra_char(c: char) -> bool { ('\u{093E}'..='\u{094C}').contains(&c) }

fn clean_sanskrit_surface(text: &str) -> String {
    let s = re_f(r"(?s)\+\+\+.*?\+\+\+").replace_all(text, " ").to_string();
    let s = re_f(r"(?s)<!--.*?-->").replace_all(&s, " ").to_string();
    let s = re_f(r"\[\[([^|\]]+)\|([^\]]+)\]\]").replace_all(&s, "$1 $2").to_string();
    let s = re_f(r"\[\^?[0-9०-९P.]+\]").replace_all(&s, " ").to_string();
    let s = re_f(r"[\u0951-\u0954\u1cd0-\u1cf4\u1cf7-\u1cff\u200c\u200d᳓᳙]").replace_all(&s, "").to_string();
    let s = s.replace('ᳵ', "ः").replace('ᳶ', "ः").replace('ळ', "ल");
    let s = re_f(r"[यवल]्ँ").replace_all(&s, "ं").to_string();
    let s = re_f(r"[ङञणनम]्").replace_all(&s, "ं").to_string();
    let s = s.replace('ँ', "ं");
    // Restore initial/post-space/post-o/e avagraha as word-initial `अ`
    let s = re_f(r"(^|[\s,।॥\-–—ोे])ऽ").replace_all(&s, "${1} अ").to_string();
    let s = s.replace('ऽ', "");
    // Normalize Vedic sandhi geminates & word-final sibilant-visarga assimilations
    let s = s.replace("त्त्र", "त्र").replace("द्ध्व", "ध्व");
    let s = re_f(r"([अ-हइ-औि-ौ])[शषस]्(?=(?:\s+|[-–—]|$))").replace_all(&s, "${1}ः ").to_string();
    let s = re_f(r"([अ-हइ-औि-ौ])स्(?=स्[क-ह])").replace_all(&s, "${1}ः ").to_string();
    let s = re_f(r"([अ-हइ-औि-ौ])श्(?=श[क-हअ-औि-ौ])").replace_all(&s, "${1}ः ").to_string();
    let s = re_f(r"थ्(?=\s+स)").replace_all(&s, "त्").to_string();
    re_f(r"[*_+#>]").replace_all(&s, " ").to_string()
}

pub fn forward_fuse_candidates(left: &str, right: &str) -> std::collections::HashSet<String> {
    let l_clean = re_f(r"[\s\-\u2013\u2014>]+").replace_all(&sanscript::accent::strip_accents(left), "").to_string();
    let r_clean = re_f(r"[\s\-\u2013\u2014>]+").replace_all(&sanscript::accent::strip_accents(right), "").to_string();
    let mut cands: std::collections::HashSet<String> = std::collections::HashSet::new();
    if l_clean.is_empty() || r_clean.is_empty() { return cands; }
    cands.insert(canonical_sandhi_skeleton(&format!("{} {}", l_clean, r_clean)));
    let r0 = r_clean.chars().next().unwrap();
    let r0s = r0.to_string();

    // 1. Vowel sandhi
    if "अआइईउऊऋॠएऐओऔ".contains(r0) {
        let lchars: Vec<char> = l_clean.chars().collect();
        if let Some(&last) = lchars.last() {
            let (stem, matra): (String, Option<String>) = if is_matra_char(last) {
                (lchars[..lchars.len()-1].iter().collect(), Some(last.to_string()))
            } else if is_cons(last) {
                (l_clean.clone(), Some(String::new()))
            } else {
                (l_clean.clone(), None)
            };
            if let Some(matra) = matra {
                if let Some(merged_m) = vowel_sandhi_merger(&matra, &r0s) {
                    let rest: String = r_clean.chars().skip(1).collect();
                    cands.insert(canonical_sandhi_skeleton(&format!("{}{}{}", stem, merged_m, rest)));
                }
                if let Some(yan) = yan_sandhi(&matra) {
                    cands.insert(canonical_sandhi_skeleton(&format!("{}{} {}", stem, yan, r_clean)));
                }
            }
            // Elided avagraha or पूर्वसवर्ण
            if (last == 'े' || last == 'ो') && r0 == 'अ' {
                let rest: String = r_clean.chars().skip(1).collect();
                cands.insert(canonical_sandhi_skeleton(&format!("{}ऽ{}", l_clean, rest)));
            }
        }
    }

    // 2. Visarga sandhi
    if l_clean.ends_with('ः') {
        let base: String = l_clean.chars().take(l_clean.chars().count()-1).collect();
        if matches!(r0, 'त'|'थ'|'स') { cands.insert(canonical_sandhi_skeleton(&format!("{}स्{}", base, r_clean))); }
        if matches!(r0, 'च'|'छ'|'श') { cands.insert(canonical_sandhi_skeleton(&format!("{}श्{}", base, r_clean))); }
        if matches!(r0, 'ट'|'ठ'|'ष') { cands.insert(canonical_sandhi_skeleton(&format!("{}ष्{}", base, r_clean))); }
        let base_chars: Vec<char> = base.chars().collect();
        if let Some(&blast) = base_chars.last() {
            if is_cons(blast) {
                if r0 == 'अ' {
                    let rest: String = r_clean.chars().skip(1).collect();
                    cands.insert(canonical_sandhi_skeleton(&format!("{}ोऽ{}", base, rest)));
                }
                cands.insert(canonical_sandhi_skeleton(&format!("{}ो{}", base, r_clean)));
                cands.insert(canonical_sandhi_skeleton(&format!("{}{}", base, r_clean)));
            } else {
                cands.insert(canonical_sandhi_skeleton(&format!("{}र् {}", base, r_clean)));
            }
        } else {
            cands.insert(canonical_sandhi_skeleton(&format!("{}र् {}", base, r_clean)));
        }
    }

    // 3. Final त्/द् assimilation across newline
    if l_clean.ends_with("त्") || l_clean.ends_with("द्") {
        let base: String = l_clean.chars().take(l_clean.chars().count()-2).collect(); // remove त् (2 chars)
        for rep in ["द्", "त्", "च्", "ज्", "ल्", "न्"] {
            cands.insert(canonical_sandhi_skeleton(&format!("{}{} {}", base, rep, r_clean)));
        }
        if r0 == 'ह' {
            let rest: String = r_clean.chars().skip(1).collect();
            cands.insert(canonical_sandhi_skeleton(&format!("{}द्ध{}", base, rest)));
        }
        if r0 == 'श' {
            let rest: String = r_clean.chars().skip(1).collect();
            cands.insert(canonical_sandhi_skeleton(&format!("{}च्छ{}", base, rest)));
        }
    }
    cands
}

pub fn rejoin_merger_violations(raw_input: &str, output_text: &str) -> String {
    if !output_text.contains('-') && !output_text.contains('–') {
        return output_text.to_string();
    }
    let pat = re_f(r"([\u0905-\u0939][\u0900-\u094c\u094e-\u0963]*)(?<!\u094d)[-–—]+([\u0905-\u0914][\u0900-\u0963]*)");
    let raw_compact = re_r(r"\s+").replace_all(raw_input, "").to_string();

    let fix_chunk = |chunk: &str| -> String {
        let mut cur = chunk.to_string();
        loop {
            let prev = cur.clone();
            // replace using manual iteration
            let mut out = String::new();
            let mut last = 0usize;
            let mut changed = false;
            for capres in pat.captures_iter(&cur) {
                let Ok(cap) = capres else { continue; };
                let m = cap.get(0).unwrap();
                out.push_str(&cur[last..m.start()]);
                let left = cap.get(1).unwrap().as_str();
                let right = cap.get(2).unwrap().as_str();
                let full = m.as_str();
                let replacement = if raw_compact.contains(&(left.to_string() + right)) || raw_compact.contains(full) {
                    full.to_string()
                } else {
                    let lchars: Vec<char> = left.chars().collect();
                    let lastc = *lchars.last().unwrap();
                    let (stem, matra): (String, Option<String>) = if is_matra_char(lastc) {
                        (lchars[..lchars.len()-1].iter().collect(), Some(lastc.to_string()))
                    } else if is_cons(lastc) {
                        (left.to_string(), Some(String::new()))
                    } else {
                        (left.to_string(), None)
                    };
                    let merged = matra.and_then(|mat| {
                        let r0 = right.chars().next().unwrap().to_string();
                        vowel_sandhi_merger(&mat, &r0).map(|mm| {
                            let rest: String = right.chars().skip(1).collect();
                            format!("{}{}{}", stem, mm, rest)
                        })
                    });
                    match merged {
                        Some(mg) if raw_compact.contains(&mg) => { changed = true; mg }
                        _ => full.to_string(),
                    }
                };
                out.push_str(&replacement);
                last = m.end();
            }
            out.push_str(&cur[last..]);
            cur = out;
            if !changed && cur == prev { break; }
            // if changed but pattern might match again, loop
            if cur == prev { break; }
        }
        cur
    };

    // split by sug_or_tag_re keeping tokens
    let mut parts: Vec<String> = Vec::new();
    let mut last = 0usize;
    for capres in sug_or_tag_re().find_iter(output_text) {
        let Ok(m) = capres else { continue; };
        parts.push(fix_chunk(&output_text[last..m.start()]));
        parts.push(output_text[m.start()..m.end()].to_string());
        last = m.end();
    }
    parts.push(fix_chunk(&output_text[last..]));
    parts.join("")
}

#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct RejoinBatchReport {
    pub checked_files: usize,
    pub modified_files: usize,
    pub modified_paths: Vec<PathBuf>,
    pub skipped_missing_raw: usize,
}

/// Apply `rejoin_merger_violations` to a single `(raw_path, out_path)` file pair.
/// Returns `Ok(true)` if the output changed (and writes it unless `dry_run` is true).
pub fn rejoin_merger_violations_in_pair(
    raw_path: &Path,
    out_path: &Path,
    dry_run: bool,
) -> Result<bool, String> {
    let raw = fs::read_to_string(raw_path)
        .map_err(|e| format!("Failed reading raw file {}: {e}", raw_path.display()))?;
    let out = fs::read_to_string(out_path)
        .map_err(|e| format!("Failed reading output file {}: {e}", out_path.display()))?;
    let fixed = rejoin_merger_violations(&raw, &out);
    if fixed == out {
        return Ok(false);
    }
    if !dry_run {
        fs::write(out_path, &fixed)
            .map_err(|e| format!("Failed writing output file {}: {e}", out_path.display()))?;
    }
    Ok(true)
}

/// Batch `rejoin_merger_violations` across paired chunk files in `out_dir` (and `raw_dir`,
/// defaulting to `out_dir`). By default pairs `out_NNN.md` with `in_NNN.txt`; customizable
/// via prefixes and extensions (including empty prefix to pair `<stem><out_ext>` with `<stem><raw_ext>`).
pub fn rejoin_merger_violations_in_dir(
    out_dir: &Path,
    raw_dir: Option<&Path>,
    raw_prefix: &str,
    raw_ext: &str,
    out_prefix: &str,
    out_ext: &str,
    dry_run: bool,
) -> Result<RejoinBatchReport, String> {
    if !out_dir.is_dir() {
        return Err(format!("Not a directory: {}", out_dir.display()));
    }
    let raw_base = raw_dir.unwrap_or(out_dir);
    if !raw_base.is_dir() {
        return Err(format!("Raw directory does not exist: {}", raw_base.display()));
    }
    let mut out_files: Vec<PathBuf> = fs::read_dir(out_dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok().map(|x| x.path()))
        .filter(|p| {
            p.is_file()
                && p.file_name()
                    .and_then(|s| s.to_str())
                    .is_some_and(|n| n.starts_with(out_prefix) && n.ends_with(out_ext) && n.len() > out_prefix.len() + out_ext.len())
        })
        .collect();
    out_files.sort();

    let mut report = RejoinBatchReport::default();
    for out_path in out_files {
        let fname = out_path.file_name().and_then(|s| s.to_str()).unwrap_or("");
        let stem_id = &fname[out_prefix.len()..fname.len() - out_ext.len()];
        let raw_path = raw_base.join(format!("{raw_prefix}{stem_id}{raw_ext}"));
        if !raw_path.is_file() {
            report.skipped_missing_raw += 1;
            continue;
        }
        report.checked_files += 1;
        if rejoin_merger_violations_in_pair(&raw_path, &out_path, dry_run)? {
            report.modified_files += 1;
            report.modified_paths.push(out_path);
        }
    }
    Ok(report)
}

#[derive(Clone)]
struct WordMatch {
    start: usize, // char offset in output_text
    end: usize,
    text: String,
    g1: Option<String>,
}

fn dev_word_chunks(output_text: &str) -> Vec<WordMatch> {
    let mut out = Vec::new();
    for capres in dev_word_chunk_re().captures_iter(output_text) {
        let Ok(cap) = capres else { continue; };
        let m = cap.get(0).unwrap();
        let full = m.as_str().to_string();
        if full.starts_with("[[P") || full.starts_with("<<MULAM") || full.starts_with("<!--") || full == "[[??]]" {
            continue;
        }
        out.push(WordMatch { start: m.start(), end: m.end(), text: full, g1: cap.get(1).map(|g| g.as_str().to_string()) });
    }
    out
}

fn char_to_byte(s: &str, char_idx: usize) -> usize {
    s.char_indices().nth(char_idx).map(|(b, _)| b).unwrap_or(s.len())
}
fn byte_to_char(s: &str, byte_idx: usize) -> usize {
    s[..byte_idx.min(s.len())].chars().count()
}

// Simple SequenceMatcher (Ratcliff/Obershelp) producing opcodes.
#[derive(Debug, Clone)]
struct Opcode { tag: &'static str, i1: usize, i2: usize, j1: usize, j2: usize }

fn longest_common_subseq(a: &[String], b: &[String], alo: usize, ahi: usize, blo: usize, bhi: usize) -> Option<(usize, usize, usize)> {
    let mut best_i = alo; let mut best_j = blo; let mut best_k = 0usize;
    // build index of b
    let mut j2len: std::collections::HashMap<&str, Vec<usize>> = std::collections::HashMap::new();
    for j in blo..bhi {
        j2len.entry(b[j].as_str()).or_default().push(j);
    }
    let mut new_j2len: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
    for i in alo..ahi {
        let mut local: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
        if let Some(js) = j2len.get(a[i].as_str()) {
            for &j in js {
                if j < blo { continue; }
                if j >= bhi { break; }
                let k = new_j2len.get(&(j.wrapping_sub(1))).copied().unwrap_or(0) + 1;
                local.insert(j, k);
                if k > best_k { best_i = i + 1 - k; best_j = j + 1 - k; best_k = k; }
            }
        }
        new_j2len = local;
    }
    if best_k > 0 { Some((best_i, best_j, best_k)) } else { None }
}

fn matching_blocks(a: &[String], b: &[String]) -> Vec<(usize, usize, usize)> {
    let mut queue: Vec<(usize, usize, usize, usize)> = vec![(0, a.len(), 0, b.len())];
    let mut blocks: Vec<(usize, usize, usize)> = Vec::new();
    while let Some((alo, ahi, blo, bhi)) = queue.pop() {
        if let Some((i, j, k)) = longest_common_subseq(a, b, alo, ahi, blo, bhi) {
            queue.push((alo, i, blo, j));
            queue.push((i + k, ahi, j + k, bhi));
            blocks.push((i, j, k));
        }
    }
    blocks.sort();
    // merge adjacent
    let mut merged: Vec<(usize, usize, usize)> = Vec::new();
    for (i,j,k) in blocks {
        if let Some(last) = merged.last_mut() {
            if last.0 + last.2 == i && last.1 + last.2 == j {
                last.2 += k; continue;
            }
        }
        merged.push((i,j,k));
    }
    merged.push((a.len(), b.len(), 0));
    merged
}

fn get_opcodes(a: &[String], b: &[String]) -> Vec<Opcode> {
    let mut out = Vec::new();
    let mut i = 0usize; let mut j = 0usize;
    for (ai, bj, size) in matching_blocks(a,b) {
        let mut tag: Option<&'static str> = None;
        if i < ai && j < bj { tag = Some("replace"); }
        else if i < ai { tag = Some("delete"); }
        else if j < bj { tag = Some("insert"); }
        if let Some(t) = tag { out.push(Opcode { tag: t, i1: i, i2: ai, j1: j, j2: bj }); }
        i = ai + size; j = bj + size;
        if size > 0 { out.push(Opcode { tag: "equal", i1: ai, i2: ai+size, j1: bj, j2: bj+size }); }
    }
    out
}

fn group_sandhi_items(out_items: &[WordMatch], output_text: &str, r_skel_set: &std::collections::HashSet<String>) -> Vec<(Vec<usize>, String)> {
    let mut grouped: Vec<(Vec<usize>, String)> = Vec::new();
    let mut i = 0usize;
    while i < out_items.len() {
        let mut grp: Vec<usize> = vec![i];
        let mut cur_skel = if out_items[i].g1.is_some() {
            canonical_sandhi_skeleton(out_items[i].g1.as_ref().unwrap())
        } else {
            canonical_sandhi_skeleton(&out_items[i].text)
        };
        while i + 1 < out_items.len() && out_items[i].g1.is_none() && out_items[i + 1].g1.is_none() {
            let between = &output_text[out_items[i].end..out_items[i+1].start];
            let stripped = re_r(r"[\s>]+").replace_all(between, "").to_string();
            if !stripped.is_empty() { break; }
            let has_nl = between.contains('\n');
            let left_txt = &output_text[out_items[grp[0]].start..out_items[i].end];
            let right_txt = &out_items[i + 1].text;
            let mut matched_skel: Option<String> = None;
            if out_items[i].text.ends_with('्') || out_items[i].text.ends_with('ो') || out_items[i].text.ends_with('े') || right_txt.starts_with('ऽ') {
                let cand = canonical_sandhi_skeleton(&format!("{} {}", left_txt, right_txt));
                if r_skel_set.contains(&cand) { matched_skel = Some(cand); }
            }
            if matched_skel.is_none() && has_nl {
                let hits: Vec<String> = forward_fuse_candidates(&cur_skel, right_txt).into_iter().filter(|c| r_skel_set.contains(c)).collect();
                if let Some(h) = hits.into_iter().next() { matched_skel = Some(h); }
            }
            if let Some(ms) = matched_skel {
                i += 1;
                grp.push(i);
                cur_skel = ms;
            } else {
                break;
            }
        }
        grouped.push((grp, cur_skel));
        i += 1;
    }
    grouped
}

pub fn wrap_silent_mutations(raw_input: &str, output_text: &str, allow_suggestions: bool) -> String {
    let raw_token_re = re_f(r"[\u0900-\u0963\u0971-\u097f\u1cd0-\u1cff]+");
    let mut raw_tokens: Vec<String> = Vec::new();
    for m in raw_token_re.find_iter(raw_input) {
        if let Ok(m) = m { raw_tokens.push(m.as_str().to_string()); }
    }
    let out_items = dev_word_chunks(output_text);
    if raw_tokens.is_empty() || out_items.is_empty() { return output_text.to_string(); }

    let raw_skels: Vec<String> = raw_tokens.iter().map(|t| canonical_sandhi_skeleton(t)).collect();
    let grouped = group_sandhi_items(&out_items, output_text, &raw_skels.iter().cloned().collect());
    let grp_skels: Vec<String> = grouped.iter().map(|(_, sk)| sk.clone()).collect();
    if raw_skels.join("") == grp_skels.join("") { return output_text.to_string(); }

    let sm = get_opcodes(&raw_skels, &grp_skels);
    let mut replacements: Vec<(usize, usize, String)> = Vec::new();
    for op in sm {
        if op.tag != "replace" || op.i1 >= op.i2 || op.j1 >= op.j2 { continue; }
        let raw_span = raw_tokens[op.i1..op.i2].join(" ");
        let first_m = &out_items[grouped[op.j1].0[0]];
        let last_grp = &grouped[op.j2 - 1].0;
        let last_m = &out_items[*last_grp.last().unwrap()];
        let out_span = output_text[first_m.start..last_m.end].to_string();
        if out_span.contains("[[") || out_span.contains('\n') || canonical_sandhi_skeleton(&raw_span) == canonical_sandhi_skeleton(&out_span) {
            continue;
        }
        let rep = if allow_suggestions { format!("[[{}|{}]]", raw_span, out_span) } else { raw_span };
        replacements.push((first_m.start, last_m.end, rep));
    }

    if replacements.is_empty() { return output_text.to_string(); }
    let mut rebuilt = String::new();
    let mut cursor = 0usize;
    for (s_idx, e_idx, rep) in replacements {
        rebuilt.push_str(&output_text[cursor..s_idx]);
        rebuilt.push_str(&rep);
        cursor = e_idx;
    }
    rebuilt.push_str(&output_text[cursor..]);
    rebuilt
}

pub fn enforce_post_guards(raw_input: &str, model_output: &str, allow_suggestions: bool) -> String {
    let out = strip_llm_wrappers(model_output);
    let out = rejoin_merger_violations(raw_input, &out);
    wrap_silent_mutations(raw_input, &out, allow_suggestions)
}

#[derive(Debug, Clone)]
pub struct NonSanskritCleanConfig {
    pub strip_todo_comments: bool,
    pub convert_ascii_dandas: bool,
    pub rejoin_english_hyphen_space: bool,
    pub renumber_footnotes: bool,
    pub balance_asterisks: bool,
    pub skip_pages: bool,
    pub strip_drive_ocr_artifacts: bool,
    pub initial_last_page: usize,
    pub max_page: usize,
    pub extra_drop_regex: Option<String>,
}

impl Default for NonSanskritCleanConfig {
    fn default() -> Self {
        Self {
            strip_todo_comments: true,
            convert_ascii_dandas: true,
            rejoin_english_hyphen_space: false,
            renumber_footnotes: true,
            balance_asterisks: true,
            skip_pages: false,
            strip_drive_ocr_artifacts: false,
            initial_last_page: 0,
            max_page: 0,
            extra_drop_regex: None,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct NonSanskritCleanReport {
    pub text: String,
    pub last_page: usize,
    pub dropped_hallucinated_footnotes: usize,
    pub kept_footnotes: usize,
}

fn normalize_alnum_probe(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if ch.is_alphanumeric() {
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
        }
    }
    out
}

fn devanagari_digits_to_ascii(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '०' => '0',
            '१' => '1',
            '२' => '2',
            '३' => '3',
            '४' => '4',
            '५' => '5',
            '६' => '6',
            '७' => '7',
            '८' => '8',
            '९' => '9',
            _ => c,
        })
        .collect()
}

fn has_devanagari(s: &str) -> bool {
    s.chars().any(|c| ('\u{0900}'..='\u{097F}').contains(&c))
}

fn count_unescaped_asterisks(s: &str) -> Vec<usize> {
    let bytes = s.as_bytes();
    let mut positions = Vec::new();
    for (idx, &b) in bytes.iter().enumerate() {
        if b == b'*' {
            let mut backslashes = 0usize;
            let mut k = idx;
            while k > 0 && bytes[k - 1] == b'\\' {
                backslashes += 1;
                k -= 1;
            }
            if backslashes % 2 == 0 {
                positions.push(idx);
            }
        }
    }
    positions
}

fn is_markdown_table_line(line: &str) -> bool {
    let t = line.trim();
    t.starts_with('|') && t.matches('|').count() >= 2 && !has_devanagari(t)
}

fn rejoin_english_hyphen_breaks(text: &str) -> String {
    const KEEP_SECOND: &[&str] = &[
        "and", "or", "to", "of", "in", "by", "as", "is", "it", "at", "on", "for",
        "from", "with", "that", "this", "the", "a", "an", "but", "not", "so", "if",
    ];
    let re = re_r(r"\b([A-Za-zÀ-ÖØ-öø-ÿ]{2,})- ([a-zà-öø-ÿ]{2,})\b");
    re.replace_all(text, |caps: &regex::Captures| {
        let w1 = &caps[1];
        let w2 = &caps[2];
        if KEEP_SECOND.contains(&w2.to_ascii_lowercase().as_str()) {
            caps[0].to_string()
        } else {
            format!("{w1}{w2}")
        }
    })
    .into_owned()
}

fn collapse_raw_brackets_preserving_markers(s: &str) -> String {
    let valid_marker_re = re_r(r"^\[\[(?:P\d+[a-zA-Z]?|\?\?)\]\]");
    let mut out = String::with_capacity(s.len());
    let mut i = 0usize;
    while i < s.len() {
        let rest = &s[i..];
        if let Some(m) = valid_marker_re.find(rest) {
            out.push_str(m.as_str());
            i += m.end();
        } else if rest.starts_with("[[") {
            let mut k = 2usize;
            while k < rest.len() && rest.as_bytes()[k] == b'[' {
                k += 1;
            }
            out.push('[');
            i += k;
        } else if rest.starts_with("]]") {
            let mut k = 2usize;
            while k < rest.len() && rest.as_bytes()[k] == b']' {
                k += 1;
            }
            out.push(']');
            i += k;
        } else if let Some(ch) = rest.chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

pub fn clean_non_sanskrit_markdown(
    text: &str,
    source_text: Option<&str>,
    cfg: &NonSanskritCleanConfig,
) -> Result<NonSanskritCleanReport, String> {
    let (fm, body_raw) = if let Ok(Some(m)) = frontmatter_block_re().find(text) {
        (text[..m.end()].to_string(), text[m.end()..].to_string())
    } else {
        (String::new(), text.to_string())
    };

    let extra_drop_re = match cfg.extra_drop_regex.as_deref() {
        Some(pat) if !pat.trim().is_empty() => {
            Some(Regex::new(pat).map_err(|e| format!("Invalid extra_drop_regex '{pat}': {e}"))?)
        }
        _ => None,
    };

    let mut txt = body_raw;
    if cfg.strip_todo_comments {
        txt = re_r(r"<!--\s*TODO:[^>]*-->\s*").replace_all(&txt, "").into_owned();
    }
    if cfg.strip_drive_ocr_artifacts {
        // Unescape Google Docs / Drive OCR markdown escapes & strip ** bold fragments
        txt = re_r(r"\\([-\[\].:*()#_+!>])")
            .replace_all(&txt, "$1")
            .into_owned();
        txt = txt.replace("**", "");
        txt = collapse_raw_brackets_preserving_markers(&txt);
        // Strip lines consisting solely of junk punctuation (e.g. "", '', ---, *)
        let junk_line_re = re_r(r#"^[\s"'`.,:;*\-_=~|\\]+$"#);
        txt = txt
            .lines()
            .map(|ln| if junk_line_re.is_match(ln) { "" } else { ln })
            .collect::<Vec<_>>()
            .join("\n");
    }
    txt = strip_llm_wrappers(&txt);
    txt = re_r(r"(?m)^```(?:markdown|md)?\s*$")
        .replace_all(&txt, "")
        .into_owned();
    txt = re_r(r"(?m)^<\s*$").replace_all(&txt, ">").into_owned();
    txt = re_r(r"\[\[([^\|\[\]\n]+)\|([^\)\]\n]+)\)")
        .replace_all(&txt, "[[$1|$2]]")
        .into_owned();

    // Fix closed [[...]] spans: preserve [[??]] and [[Pnnn]]; unwrap identical [[a|a]] and bare [[word]]
    let page_or_unk_re = re_r(r"^(?:\?\?|P\d+[a-zA-Z]?)$");
    let bracket_re = re_r(r"\[\[([^\[\]\n]+)\]\]");
    txt = bracket_re
        .replace_all(&txt, |caps: &regex::Captures| {
            let inner = &caps[1];
            if page_or_unk_re.is_match(inner) {
                return caps[0].to_string();
            }
            if let Some((a, b)) = inner.split_once('|') {
                if a.trim() == b.trim() {
                    a.to_string()
                } else {
                    caps[0].to_string()
                }
            } else {
                inner.to_string()
            }
        })
        .into_owned();

    // Fix any trailing unclosed [[ on a line (even if earlier closed [[...]] spans exist on the same line)
    let mut lines_fixed = Vec::new();
    for ln in txt.lines() {
        let mut s = ln.to_string();
        while let Some(pos) = s.rfind("[[") {
            if s[pos + 2..].contains("]]") {
                break;
            }
            if let Some(pipe_rel) = s[pos + 2..].find('|') {
                s = format!("{}{}", &s[..pos], &s[pos + 2 + pipe_rel + 1..]);
            } else {
                s = format!("{}{}", &s[..pos], &s[pos + 2..]);
            }
        }
        lines_fixed.push(s);
    }
    txt = lines_fixed.join("\n");

    // Convert ASCII || / | outside [[...]] spans (skipping Markdown table rows)
    if cfg.convert_ascii_dandas {
        let split_re = re_r(r"\[\[[^\[\]\n]+\]\]");
        let mut out = String::with_capacity(txt.len());
        let mut last = 0usize;
        for m in split_re.find_iter(&txt) {
            let seg = &txt[last..m.start()];
            for (li, line) in seg.split_inclusive('\n').enumerate() {
                let _ = li;
                if is_markdown_table_line(line) {
                    out.push_str(line);
                } else {
                    let s = line.replace("||", "॥").replace('|', "।");
                    out.push_str(&s);
                }
            }
            out.push_str(m.as_str());
            last = m.end();
        }
        let tail = &txt[last..];
        for line in tail.split_inclusive('\n') {
            if is_markdown_table_line(line) {
                out.push_str(line);
            } else {
                let s = line.replace("||", "॥").replace('|', "।");
                out.push_str(&s);
            }
        }
        txt = out;
    }

    // Normalize ^[n] -> [^n]
    txt = re_r(r"\^\[(\d+)\]").replace_all(&txt, "[^$1]").into_owned();

    // Ensure headings start a paragraph
    txt = re_r(r"([^\n])\n(#{1,6} )")
        .replace_all(&txt, "$1\n\n$2")
        .into_owned();

    // Drop hallucinated footnote definitions when source_text is provided
    let src_norm = source_text.map(normalize_alnum_probe);
    let fn_def_line_re = re_r(r"^\[\^([^\]]+)\]:\s*(.*)$");
    let mut dropped_hallucinated = 0usize;
    let mut kept_lines = Vec::new();
    for ln in txt.lines() {
        if let Some(ref sn) = src_norm {
            if let Some(caps) = fn_def_line_re.captures(ln) {
                let body = caps[2].trim();
                let prefix_40: String = body.chars().take(40).collect();
                let probe = normalize_alnum_probe(&prefix_40);
                let plen = probe.chars().count();
                let min_len = if has_devanagari(&probe) { 6 } else { 8 };
                if plen >= min_len {
                    let take_n = if has_devanagari(&probe) { 10 } else { 14 };
                    let needle: String = probe.chars().take(take_n).collect();
                    if !sn.contains(&needle) {
                        dropped_hallucinated += 1;
                        continue;
                    }
                }
            }
        }
        kept_lines.push(ln);
    }
    txt = kept_lines.join("\n");
    txt = re_r(r"\n(\[\^[^\]]+\]:)")
        .replace_all(&txt, "\n\n$1")
        .into_owned();

    if cfg.rejoin_english_hyphen_space {
        txt = rejoin_english_hyphen_breaks(&txt);
    }

    let boilerplate_re = re_r(
        r"(?i)CC-?0|Digitized by|Digitization by|eGangotri|MICROCOPY RESOLUTION TEST CHART|NATIONAL BUREAU OF STANDARDS",
    );
    let para_split_re = re_r(r"\n\s*\n+");
    let mut clean_paras = Vec::new();
    for raw_p in para_split_re.split(txt.trim()) {
        let raw_p = raw_p.trim();
        if raw_p.is_empty() {
            continue;
        }
        let mut kept = Vec::new();
        for ln in raw_p.lines() {
            let s = ln.trim();
            if boilerplate_re.is_match(s) {
                continue;
            }
            if let Some(ref ex) = extra_drop_re {
                if ex.is_match(s) {
                    continue;
                }
            }
            kept.push(ln.trim_end());
        }
        if !kept.is_empty() {
            let p2 = kept.join("\n").trim().to_string();
            if matches!(p2.as_str(), "*" | "*." | "**") {
                continue;
            }
            clean_paras.push(p2);
        }
    }

    // Page-marker normalization & footnote collection
    let mut last_page = cfg.initial_last_page;
    let standalone_num_re = re_r(r"^\[?\(?\s*([०-९]{1,4}|\d{1,4})\s*\)?\]?$");
    let standalone_pm_re = re_r(r"^\[\[P(\d+)\]\]$");
    let inline_pm_re = re_r(r"\[\[P(\d+)\]\]");
    let fn_def_para_re = re_r(r"(?s)^\[\^([^\]]+)\]:\s*(.*)$");

    let mut stage_paras: Vec<String> = Vec::new();
    let mut fn_counter = 0usize;

    for p in clean_paras {
        let mut s = p.trim().to_string();
        if cfg.skip_pages {
            if standalone_pm_re.is_match(&s) {
                continue;
            }
            s = inline_pm_re.replace_all(&s, "").trim().to_string();
            if s.is_empty() {
                continue;
            }
        } else if cfg.max_page > 0 {
            if let Some(caps) = standalone_num_re.captures(&s) {
                if let Ok(val) = devanagari_digits_to_ascii(&caps[1]).parse::<usize>() {
                    if val > last_page && val <= last_page + 25 && val <= cfg.max_page {
                        last_page = val;
                        stage_paras.push(format!("[[P{val}]]"));
                        continue;
                    }
                }
            }
            if let Some(caps) = standalone_pm_re.captures(&s) {
                if let Ok(val) = caps[1].parse::<usize>() {
                    if val > last_page && val <= last_page + 25 && val <= cfg.max_page {
                        last_page = val;
                        stage_paras.push(s);
                    }
                    continue;
                }
            }
            s = inline_pm_re
                .replace_all(&s, |caps: &regex::Captures| {
                    if let Ok(val) = caps[1].parse::<usize>() {
                        if val > last_page && val <= last_page + 25 && val <= cfg.max_page {
                            last_page = val;
                            return format!(" [[P{val}]] ");
                        }
                    }
                    String::new()
                })
                .trim()
                .to_string();
            if s.is_empty() {
                continue;
            }
        }

        if cfg.renumber_footnotes {
            if let Some(caps) = fn_def_para_re.captures(&s) {
                let old_id = &caps[1];
                let def_body = caps[2].trim();
                fn_counter += 1;
                let tok = format!("<<FN_{fn_counter}>>");
                let old_ref = format!("[^{old_id}]");
                let mut matched = false;
                let start_j = stage_paras.len().saturating_sub(6);
                for j in (start_j..stage_paras.len()).rev() {
                    if stage_paras[j].contains(&old_ref) {
                        stage_paras[j] = stage_paras[j].replacen(&old_ref, &tok, 1);
                        matched = true;
                        break;
                    }
                }
                if !matched {
                    for j in (0..stage_paras.len()).rev() {
                        let t = stage_paras[j].trim();
                        if !t.starts_with('#')
                            && !standalone_pm_re.is_match(t)
                            && !t.starts_with("<<FN_")
                        {
                            stage_paras[j] = format!("{}{}", stage_paras[j].trim_end(), tok);
                            break;
                        }
                    }
                }
                stage_paras.push(format!("{tok}: {def_body}"));
                continue;
            }
        }
        stage_paras.push(s);
    }

    let orphan_fn_re = re_f(r"\[\^[^\]]+\](?!:)");
    let fn_tok_re = re_r(r"<<FN_(\d+)>>");
    let pm_space_before_re = re_r(r"([^\s\n])(\[\[P\d+\]\])");
    let pm_space_after_re = re_r(r"(\[\[P\d+\]\])([^\s\n.,;:!?।॥\)])");

    let mut final_paras = Vec::new();
    for mut p in stage_paras {
        if cfg.renumber_footnotes {
            p = orphan_fn_re.replace_all(&p, "").into_owned();
            p = fn_tok_re.replace_all(&p, "[^$1]").into_owned();
        }
        p = pm_space_before_re.replace_all(&p, "$1 $2").into_owned();
        p = pm_space_after_re.replace_all(&p, "$1 $2").into_owned();
        p = p.trim().to_string();
        if cfg.balance_asterisks {
            let unesc = count_unescaped_asterisks(&p);
            if unesc.len() % 2 == 1 {
                let pos = *unesc.last().unwrap();
                p = format!("{}\\*{}", &p[..pos], &p[pos + 1..]);
            }
        }
        if !p.is_empty() {
            final_paras.push(p);
        }
    }

    let out_body = if final_paras.is_empty() {
        String::new()
    } else {
        format!("{}\n", final_paras.join("\n\n"))
    };
    Ok(NonSanskritCleanReport {
        text: format!("{fm}{out_body}"),
        last_page,
        dropped_hallucinated_footnotes: dropped_hallucinated,
        kept_footnotes: fn_counter,
    })
}

fn read_concatenated_source(source_path: &Path) -> Result<String, String> {
    if source_path.is_file() {
        return fs::read_to_string(source_path)
            .map_err(|e| format!("Failed reading source {}: {e}", source_path.display()));
    }
    if source_path.is_dir() {
        let mut files: Vec<PathBuf> = fs::read_dir(source_path)
            .map_err(|e| e.to_string())?
            .filter_map(|e| e.ok().map(|x| x.path()))
            .filter(|p| {
                p.is_file()
                    && p.extension()
                        .and_then(|s| s.to_str())
                        .is_some_and(|ext| ext == "md" || ext == "txt")
            })
            .collect();
        files.sort();
        let mut chunks = Vec::with_capacity(files.len());
        for f in files {
            chunks.push(
                fs::read_to_string(&f)
                    .map_err(|e| format!("Failed reading source {}: {e}", f.display()))?,
            );
        }
        return Ok(chunks.join("\n\n"));
    }
    Err(format!("Source path does not exist: {}", source_path.display()))
}

pub fn clean_non_sanskrit_path(
    input_path: &Path,
    output_path: Option<&Path>,
    source_path: Option<&Path>,
    cfg: &NonSanskritCleanConfig,
) -> Result<NonSanskritCleanReport, String> {
    let raw = read_concatenated_source(input_path)?;
    let src = match source_path {
        Some(sp) => Some(read_concatenated_source(sp)?),
        None => None,
    };
    let rep = clean_non_sanskrit_markdown(&raw, src.as_deref(), cfg)?;
    if let Some(out) = output_path {
        if let Some(parent) = out.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
        }
        fs::write(out, &rep.text)
            .map_err(|e| format!("Failed writing output {}: {e}", out.display()))?;
    } else if input_path.is_file() {
        fs::write(input_path, &rep.text)
            .map_err(|e| format!("Failed writing {}: {e}", input_path.display()))?;
    } else {
        return Err("Pass --out <FILE> when --input is a directory".to_string());
    }
    Ok(rep)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_canonical_sandhi_skeleton_equivalence() {
        let pairs = [
            ("इत्येवम्", "इत्य् एवम्"),
            ("मध्वरिः", "मध्व्-अरिः"),
            ("रामोऽस्ति", "रामो ऽस्ति"),
            ("फलमश्नुते", "फलम् अश्नुते"),
            ("जगत्कारणम्", "जगत्-कारणम्"),
            ("चिदचिद्विलक्षणस्य", "चिद्-अचिद्-विलक्षणस्य"),
            ("देवं सेवितुमेव", "देवं सेवितुम् एव"),
        ];
        for (a,b) in pairs {
            assert_eq!(canonical_sandhi_skeleton(a), canonical_sandhi_skeleton(b), "{} vs {}", a,b);
        }
    }

    #[test]
    fn test_rejoin_merger_violations() {
        let raw = "धर्मार्थकामाः महोत्सवः स्वप्रकाशाद्वितीयम् मध्वरिः";
        let bad_llm = "धर्म-अर्थ-कामाः महा-उत्सवः स्वप्रकाश-अद्वितीयम् मध्व्-अरिः";
        let fixed = rejoin_merger_violations(raw, bad_llm);
        assert!(fixed.contains("धर्मार्थ-कामाः"));
        assert!(fixed.contains("महोत्सवः"));
        assert!(fixed.contains("स्वप्रकाशाद्वितीयम्"));
        assert!(fixed.contains("मध्व्-अरिः"));
    }

    #[test]
    fn test_wrap_silent_mutations() {
        let raw = "जगत्कारणे तषमपि अर्थस्वभावात् क्रियते।";
        let silent_out = "जगत्-कारणे तेषाम् अपि अर्थ-स्वभावात् क्रियते।";
        let guarded = enforce_post_guards(raw, silent_out, true);
        assert!(guarded.contains("जगत्-कारणे"));
        assert!(guarded.contains("अर्थ-स्वभावात्"));
        assert!(guarded.contains("[[तषमपि|तेषाम् अपि]]"));

        let reverted = enforce_post_guards(raw, silent_out, false);
        assert!(reverted.contains("तषमपि"));
        assert!(!reverted.contains("[["));
    }

    #[test]
    fn test_rejoin_merger_violations_in_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let d = tmp.path();
        fs::write(d.join("in_001.txt"), "धर्मार्थकामाः महोत्सवः").unwrap();
        fs::write(d.join("out_001.md"), "धर्म-अर्थ-कामाः महा-उत्सवः").unwrap();
        fs::write(d.join("in_002.txt"), "मध्वरिः").unwrap();
        fs::write(d.join("out_002.md"), "मध्व्-अरिः").unwrap();
        fs::write(d.join("out_003.md"), "orphan").unwrap();

        let dry = rejoin_merger_violations_in_dir(d, None, "in_", ".txt", "out_", ".md", true).unwrap();
        assert_eq!(dry.checked_files, 2);
        assert_eq!(dry.modified_files, 1);
        assert_eq!(dry.skipped_missing_raw, 1);
        assert_eq!(fs::read_to_string(d.join("out_001.md")).unwrap(), "धर्म-अर्थ-कामाः महा-उत्सवः");

        let applied = rejoin_merger_violations_in_dir(d, None, "in_", ".txt", "out_", ".md", false).unwrap();
        assert_eq!(applied.modified_files, 1);
        assert_eq!(fs::read_to_string(d.join("out_001.md")).unwrap(), "धर्मार्थ-कामाः महोत्सवः");
        assert_eq!(fs::read_to_string(d.join("out_002.md")).unwrap(), "मध्व्-अरिः");
    }

    #[test]
    fn test_clean_non_sanskrit_markdown() {
        let src = "यथा श्रुतिः^[1] वदति।\n\n1. ऋग्वेदः १०.९०.१ अस्य वास्तविकं प्रमाणम् अस्ति।\n\n२०\n\nSome English text with *emphasis* and extra* asterisk.";
        let llm_out = "+++\ntitle = \"Test\"\n+++\n\n<!-- TODO: proofread guard -->\n```markdown\nयथा श्रुतिः^[1] वदति|| [[word|word]] [[bare]] [[a|b) [[bad|fixed\n< \n## शीर्षकम्\n\n[^1]: ऋग्वेदः १०.९०.१ अस्य वास्तविकं प्रमाणम् अस्ति।\n\n[^99]: Completely hallucinated LLM footnote not in source text at all.\n\nCC-0 Digitized by eGangotri\n\n२०\n\nSome English^[99] text with wor- ship and *emphasis* and extra* asterisk.\n\n| Col1 | Col2 |\n| --- | --- |\n```";

        let cfg = NonSanskritCleanConfig {
            rejoin_english_hyphen_space: true,
            max_page: 50,
            ..Default::default()
        };
        let rep = clean_non_sanskrit_markdown(llm_out, Some(src), &cfg).unwrap();
        assert_eq!(rep.kept_footnotes, 1);
        assert_eq!(rep.dropped_hallucinated_footnotes, 1);
        assert_eq!(rep.last_page, 20);
        assert!(rep.text.starts_with("+++\ntitle = \"Test\"\n+++\n"));
        assert!(!rep.text.contains("TODO: proofread guard"));
        assert!(!rep.text.contains("Completely hallucinated"));
        assert!(!rep.text.contains("eGangotri"));
        assert!(!rep.text.contains("[^99]"));
        assert!(rep.text.contains("श्रुतिः[^1] वदति॥ word bare [[a|b]] fixed"));
        assert!(rep.text.contains("[[P20]]"));
        assert!(rep.text.contains("worship"));
        assert!(rep.text.contains(r"extra\* asterisk."));
        assert!(rep.text.contains("| Col1 | Col2 |"));
        assert!(rep.text.contains("\n\n## शीर्षकम्\n\n"));
        assert!(rep.text.contains("\n\n[^1]: ऋग्वेदः"));
    }

    #[test]
    fn test_clean_non_sanskrit_drive_ocr_artifacts() {
        let raw = "ஸ்ரீ\\: **1979\\.**\n\n\"\"\n\n[[noise]] and [[P12]]\n\n---\n\nText\\-line";
        let cfg = NonSanskritCleanConfig {
            skip_pages: true,
            strip_drive_ocr_artifacts: true,
            ..Default::default()
        };
        let rep = clean_non_sanskrit_markdown(raw, None, &cfg).unwrap();
        assert!(!rep.text.contains("**"));
        assert!(!rep.text.contains(r"\:"));
        assert!(!rep.text.contains(r"\-"));
        assert!(!rep.text.contains("\"\""));
        assert!(!rep.text.contains("[["));
        assert!(rep.text.contains("ஸ்ரீ: 1979."));
        assert!(rep.text.contains("[noise] and"));
        assert!(rep.text.contains("Text-line"));
    }
}
